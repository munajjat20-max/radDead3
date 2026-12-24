#!/usr/bin/env python3
"""Builds RadDead's ten walker zombies, the crawler, screamer, bloater and riot zombie, their clip
and the shared walk cycle. All our own work.

    python tools/build_zombies.py [out_dir] [--only zombie_male_a]

Needs: numpy, scipy, scikit-image, fast-simplification, xatlas, pillow.

Each zombie is one skinned mesh on a Mixamo-named skeleton (`mixamorig:Hips` and so on) with a
jaw bone and three-jointed fingers. Every joint's rest rotation is zero and its axes are the
model's axes (x the zombie's left, y up, z forward), so it poses and retargets cleanly.

The body is a smooth union of tapered capsules (a signed distance field), turned into triangles,
simplified, weighted to the bones it was made from, and painted into one texture.
`crates/zs_core/src/walk_table.rs` is written from `walk_cycle` here.

The crawler has no legs, so its leg bones carry two strands of gut instead (`GUT_REST`, moved by
`crates/zs_core/src/crawl.rs`).

After a change to the shapes, paste the printed hit radii into `part_radii` in
`crates/zs_core/src/hit.rs`.
"""

import io
import json
import shutil
import struct
import subprocess
import sys
from pathlib import Path

import fast_simplification
import numpy as np
import xatlas
from PIL import Image
from scipy.ndimage import distance_transform_edt
from skimage.measure import marching_cubes

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/zs_game/assets/models/zombies"
WALK_RS = ROOT / "crates/zs_core/src/walk_table.rs"
VOXEL = 0.006
TEXTURE = 512  # ten of these sit in phone memory at once
CLIP_SECONDS = 5.83  # CLIP_LOOP_SECONDS in zombies.rs
CLIP_FPS = 15

# --- skeleton ---------------------------------------------------------------------------------


def skeleton():
    """name -> (parent, position). Left is +x."""
    bones = {
        "Hips": (None, (0, 1.00, 0)),
        "Spine": ("Hips", (0, 1.12, -0.005)),
        "Spine1": ("Spine", (0, 1.24, -0.012)),
        "Spine2": ("Spine1", (0, 1.36, -0.012)),
        "Neck": ("Spine2", (0, 1.50, -0.005)),
        "Head": ("Neck", (0, 1.60, 0.012)),
        "Jaw": ("Head", (0, 1.64, 0.025)),
        "HeadTop_End": ("Head", (0, 1.80, 0.015)),
    }
    for side, s in (("Left", 1), ("Right", -1)):
        def add(name, parent, x, y, z):
            bones[side + name] = (parent if parent in ("Spine2", "Hips") else side + parent, (s * x, y, z))

        add("Shoulder", "Spine2", 0.05, 1.46, -0.01)
        add("Arm", "Shoulder", 0.185, 1.445, -0.01)
        add("ForeArm", "Arm", 0.272, 1.17, -0.028)
        add("Hand", "ForeArm", 0.345, 0.905, 0.0)
        for finger, z in (("Index", 0.028), ("Middle", 0.005), ("Ring", -0.018), ("Pinky", -0.040)):
            add(f"Hand{finger}1", "Hand", 0.362, 0.835, z)
            add(f"Hand{finger}2", f"Hand{finger}1", 0.372, 0.792, z * 1.12 + 0.008)
            add(f"Hand{finger}3", f"Hand{finger}2", 0.372, 0.757, z * 1.2 + 0.024)
        add("HandThumb1", "Hand", 0.335, 0.878, 0.030)
        add("HandThumb2", "HandThumb1", 0.322, 0.845, 0.055)
        add("HandThumb3", "HandThumb2", 0.318, 0.815, 0.068)
        add("UpLeg", "Hips", 0.095, 0.95, 0.0)
        add("Leg", "UpLeg", 0.105, 0.52, 0.016)
        add("Foot", "Leg", 0.110, 0.095, -0.018)
        add("ToeBase", "Foot", 0.113, 0.035, 0.092)
        add("Toe_End", "ToeBase", 0.115, 0.030, 0.175)
    return bones


BONES = skeleton()
NAMES = list(BONES)
AT = {n: np.array(p, float) for n, (_, p) in BONES.items()}
# Where the crawler's leg bones rest: a line of gut hanging from the stump, `GUT_LENGTH` apart.
GUT_BONES = ("UpLeg", "Leg", "Foot", "ToeBase", "Toe_End")
GUT_REST = {side + bone: np.array((s * 0.045, 1.0 - 0.15 * i, 0.03))
            for side, s in (("Left", 1), ("Right", -1)) for i, bone in enumerate(GUT_BONES)}

# --- distance fields --------------------------------------------------------------------------


class Cone:
    """A capsule whose radius goes from `ra` to `rb`."""

    def __init__(self, bone, a, b, ra, rb=None):
        self.bone, self.a, self.b = bone, np.array(a, float), np.array(b, float)
        self.ra, self.rb = ra, ra if rb is None else rb
        r = max(self.ra, self.rb)
        self.lo, self.hi = np.minimum(self.a, self.b) - r, np.maximum(self.a, self.b) + r

    def sdf(self, p):
        ab = self.b - self.a
        t = np.clip((p - self.a) @ ab / max(ab @ ab, 1e-12), 0, 1)
        return np.linalg.norm(p - self.a - t[..., None] * ab, axis=-1) - (self.ra + (self.rb - self.ra) * t)


class Ball:
    """An ellipsoid."""

    def __init__(self, bone, centre, radii):
        self.bone, self.c, self.r = bone, np.array(centre, float), np.array(radii, float) * np.ones(3)
        self.lo, self.hi = self.c - self.r, self.c + self.r

    def sdf(self, p):
        return (np.linalg.norm((p - self.c) / self.r, axis=-1) - 1) * self.r.min()


class Block(Ball):
    """An ellipsoid swollen towards a box. Never quite flat: flat faces simplify into slivers."""

    def sdf(self, p):
        return ((np.abs((p - self.c) / self.r) ** 4).sum(-1) ** 0.25 - 1) * self.r.min()


def smooth_min(a, b, k):
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b + (a - b) * h - k * h * (1 - h)


def field(p, adds, cuts, k):
    d = np.full(p.shape[:-1], 1.0)
    for s in adds:
        d = smooth_min(d, s.sdf(p), k)
    for s in cuts:
        d = -smooth_min(-d, s.sdf(p), k * 0.5)
    return d


def surface(adds, cuts, k, triangles, voxel=VOXEL):
    """Meshes the field and simplifies it to about `triangles`."""
    lo = np.min([s.lo for s in adds], 0) - 0.03
    hi = np.max([s.hi for s in adds], 0) + 0.03
    axes = [np.arange(lo[i], hi[i] + voxel, voxel) for i in range(3)]
    d = np.full([len(a) for a in axes], 1.0)

    def window(s, pad):
        return tuple(slice(*np.searchsorted(axes[i], (s.lo[i] - pad, s.hi[i] + pad))) for i in range(3))

    def points(w):
        return np.stack(np.meshgrid(*[axes[i][w[i]] for i in range(3)], indexing="ij"), -1)

    for s in adds:
        w = window(s, k + 0.02)
        d[w] = smooth_min(d[w], s.sdf(points(w)), k)
    for s in cuts:
        w = window(s, k + 0.02)
        d[w] = -smooth_min(-d[w], s.sdf(points(w)), k * 0.5)
    v, f, _, _ = marching_cubes(d, 0.0, spacing=(voxel,) * 3)
    v = (v + lo).astype(np.float32)
    f = f.astype(np.int32)
    if len(f) > triangles:
        v, f = fast_simplification.simplify(v, f, 1 - triangles / len(f))
    v, f = v.astype(float), f.astype(int)
    if np.einsum("ij,ij->i", v[f[:, 0]], np.cross(v[f[:, 1]], v[f[:, 2]])).sum() < 0:
        f = f[:, ::-1]
    return v, f


# --- explicit pieces ---------------------------------------------------------------------------


def tube(points, radii, sides=6):
    """A closed tapered tube through `points`."""
    points = np.array(points, float)
    radii = np.broadcast_to(radii, len(points))
    tangent = np.gradient(points, axis=0)
    tangent /= np.linalg.norm(tangent, axis=1, keepdims=True)
    normal = np.cross(tangent[0], (0.31, 0.11, 0.94))
    rings = []
    for t, p, r in zip(tangent, points, radii):
        normal = normal - t * (normal @ t)
        normal /= np.linalg.norm(normal)
        other = np.cross(t, normal)
        angle = np.linspace(0, 2 * np.pi, sides, endpoint=False)
        rings.append(p + r * (np.cos(angle)[:, None] * normal + np.sin(angle)[:, None] * other))
    v = np.concatenate(rings + [points[:1], points[-1:]])
    f = []
    n = len(points)
    for i in range(n - 1):
        for j in range(sides):
            a, b = i * sides + j, i * sides + (j + 1) % sides
            f += [(a, b, b + sides), (a, b + sides, a + sides)]
    for j in range(sides):
        f += [(n * sides, (j + 1) % sides, j), (n * sides + 1, (n - 1) * sides + j, (n - 1) * sides + (j + 1) % sides)]
    return v, np.array(f)


# --- one zombie --------------------------------------------------------------------------------

FLESH, BONE, TOOTH, GORE, HAIR, NAIL, CLOTH, EYE, HELMET, VISOR, VEST, PLATE, BOIL, GUARD, GUT = range(15)

# name: (female, girth, height of the belly's hollow, wound side (0 none), features,
#        skin, shirt, trousers)
ZOMBIES = {
    "zombie_male_a": (False, 1.00, 1.0, 1, {"ribs", "shirt", "trousers"}, (132, 138, 112), (70, 62, 52), (38, 42, 50)),
    "zombie_male_b": (False, 0.90, 1.3, 0, {"gut", "trousers", "cheek"}, (148, 134, 118), (0, 0, 0), (58, 48, 34)),
    "zombie_male_c": (False, 1.12, 0.6, 0, {"spikes", "growth", "shirt", "trousers"}, (112, 122, 104), (52, 34, 32), (30, 30, 32)),
    "zombie_male_d": (False, 0.94, 1.1, -1, {"cheek", "armbone", "shirt", "trousers"}, (140, 142, 128), (44, 56, 66), (46, 40, 32)),
    "zombie_male_e": (False, 1.22, 0.4, 0, {"growth", "elbow", "trousers"}, (128, 112, 106), (0, 0, 0), (36, 46, 40)),
    "zombie_female_a": (True, 0.88, 1.0, -1, {"ribs", "hair", "shirt", "skirt"}, (150, 148, 130), (92, 82, 76), (64, 30, 30)),
    "zombie_female_b": (True, 0.84, 1.2, 0, {"cheek", "hair", "shirt", "trousers"}, (136, 144, 126), (40, 52, 46), (32, 36, 52)),
    "zombie_female_c": (True, 0.92, 1.4, 0, {"gut", "hair", "shirt", "skirt"}, (146, 130, 120), (110, 100, 80), (40, 34, 30)),
    "zombie_female_d": (True, 0.86, 1.0, 1, {"spikes", "hair", "skirt", "shirt"}, (118, 126, 122), (34, 34, 40), (34, 34, 40)),
    "zombie_female_e": (True, 0.90, 1.2, 1, {"ribs", "armbone", "hair", "trousers"}, (144, 126, 112), (0, 0, 0), (48, 44, 56)),
    # Keep new ones at the end: a zombie's place in this list is its seed.
    "zombie_crawler": (False, 0.95, 1.1, 1, {"stump", "ribs", "mud"}, (112, 106, 82), (0, 0, 0), (0, 0, 0)),
    "zombie_screamer": (False, 0.74, 1.7, 0, {"scream", "hair", "shirt"}, (176, 172, 160), (158, 150, 134), (158, 150, 134)),
    "zombie_bloater": (False, 1.24, 0.0, 0, {"belly", "trousers"}, (152, 150, 104), (0, 0, 0), (44, 40, 36)),
    "zombie_riot": (False, 1.10, 0.5, 0, {"riot", "trousers"}, (164, 158, 138), (0, 0, 0), (30, 34, 46)),
}
SPECIAL = [n for n in ZOMBIES if "male" not in n]
# Most triangles a new body may have (the first ten are older).
MOST_TRIANGLES = 9000


def body_shapes(female, girth, hollow, wound, features):
    g = girth
    adds = [
        Ball("Hips", (0, 0.985, -0.008), (0.135 * (g + 0.08 * female), 0.095, 0.092 * g)),
        Cone("Spine", (0, 1.03, -0.002), (0, 1.14, -0.008), 0.088 * g, 0.082 * g),
        Cone("Spine1", (0, 1.14, -0.008), (0, 1.25, -0.012), 0.084 * g, 0.098 * g),
        Ball("Spine2", (0, 1.335, -0.012), ((0.142 if female else 0.165) * g, 0.140, 0.102 * g)),
        Cone("Spine2", (-0.11, 1.438, -0.022), (0.11, 1.438, -0.022), 0.052 * g),
        Cone("Neck", (0, 1.44, -0.020), (0, 1.615, 0.012), 0.052 * g, 0.040),
    ]
    cuts = [Ball("Spine", (0, 1.14, 0.155 - 0.028 * hollow), (0.085, 0.095, 0.075))]
    for y in np.arange(1.05, 1.46, 0.052):  # the knobs of the spine
        adds.append(Ball("Spine" if y < 1.16 else "Spine1" if y < 1.27 else "Spine2",
                         (0, y, -0.088 * g - 0.012 * (y > 1.22)), (0.017, 0.018, 0.021)))
    for s in (1, -1):
        if female:
            adds.append(Ball("Spine2", (s * 0.062, 1.318, 0.072 * g), (0.047, 0.043, 0.040)))
        adds.append(Cone("Spine2", (s * 0.012, 1.425, 0.072 * g), (s * 0.15, 1.458, 0.030), 0.013, 0.015))  # collar bone
        if not female:
            for i, y in enumerate((1.29, 1.248, 1.208)):  # ribs under the skin
                bone = "Spine2" if i == 0 else "Spine1"
                adds.append(Cone(bone, (s * 0.030, y - 0.02, 0.090 * g), (s * 0.105 * g, y + 0.002, 0.066 * g), 0.009))
    for side, s in (("Left", 1), ("Right", -1)):
        at = lambda n: AT[side + n]
        adds += [
            Ball(side + "Shoulder", (s * 0.165, 1.438, -0.014), (0.055 * g, 0.05 * g, 0.052 * g)),
            Cone(side + "Shoulder", (s * 0.05, 1.45, -0.02), at("Arm"), 0.05 * g, 0.045 * g),
            Cone(side + "Arm", at("Arm"), at("ForeArm"), 0.046 * g, 0.028 * g),
            Ball(side + "ForeArm", at("ForeArm"), 0.033),
            Cone(side + "ForeArm", at("ForeArm"), at("Hand"), 0.037 * g, 0.019),
            Cone(side + "UpLeg", at("UpLeg"), at("Leg"), 0.079 * g, 0.044 * g),
            Ball(side + "Leg", at("Leg") + (0, 0, 0.012), 0.047 * g),
            Cone(side + "Leg", at("Leg"), at("Leg") + (0, -0.17, -0.02), 0.050 * g, 0.048 * g),
            Cone(side + "Leg", at("Leg") + (0, -0.17, -0.02), at("Foot"), 0.046 * g, 0.027),
            Cone(side + "Foot", at("Foot") + (0, -0.03, -0.015), at("ToeBase"), 0.043, 0.030),
            Cone(side + "ToeBase", at("ToeBase"), at("Toe_End"), 0.029, 0.017),
        ]
    wounds = []
    if wound:
        wounds.append(Ball("Spine2", (wound * 0.082 * g, 1.285, 0.092 * g), (0.070, 0.080, 0.065)))
    if "gut" in features:
        wounds.append(Ball("Spine", (0.035, 1.12, 0.075 * g), (0.070, 0.065, 0.065)))
    if "growth" in features:
        adds += [Ball("LeftShoulder", (0.14, 1.50, -0.02), 0.062), Ball("LeftShoulder", (0.09, 1.52, -0.05), 0.045),
                 Ball("Neck", (0.055, 1.54, -0.02), 0.038), Ball("Spine2", (0.07, 1.40, -0.11), 0.06)]
    if "stump" in features:  # torn off above the hips
        legs = tuple(side + bone for side in ("Left", "Right") for bone in GUT_BONES)
        adds = [a for a in adds if a.bone not in legs and a.bone != "Hips"]
        adds += [Ball("Hips", (0.004, 1.045, -0.006), (0.116, 0.062, 0.084)), Ball("Hips", (-0.075, 1.005, 0.01), (0.034, 0.045, 0.034)),
                 Ball("Hips", (0.068, 0.995, -0.03), (0.030, 0.050, 0.030))]
        torn = [Ball("Hips", (0.02, 0.985, 0.012), (0.075, 0.060, 0.058)), Ball("Hips", (-0.045, 0.975, -0.045), (0.040, 0.050, 0.034)),
                Ball("Hips", (0.085, 0.965, 0.035), (0.040, 0.045, 0.040))]
        wounds += torn
    if "belly" in features:
        cuts = []
        adds += [Ball("Spine", (0, 1.120, 0.120), (0.245, 0.240, 0.250)), Ball("Hips", (0, 0.985, 0.060), (0.205, 0.115, 0.175)),
                 Ball("Spine1", (0, 1.27, 0.050), (0.180, 0.120, 0.145)), Ball("Neck", (0, 1.545, -0.004), (0.082, 0.075, 0.080)),
                 Ball("Spine2", (0, 1.44, -0.055), (0.150, 0.070, 0.075))]
        for s in (1, -1):
            adds.append(Ball("Spine2", (s * 0.080, 1.325, 0.105), (0.078, 0.066, 0.062)))
    return adds, cuts + wounds, wounds


def hand_shapes(side, s):
    """A hand on its own, meshed finer than the body so the fingers stay apart."""
    at = lambda n: AT[side + n]
    adds = [
        Cone(side + "ForeArm", at("Hand") + (-s * 0.009, 0.030, -0.001), at("Hand"), 0.018, 0.019),
        Ball(side + "Hand", at("Hand") + (s * 0.008, -0.035, -0.004), (0.015, 0.046, 0.037)),
    ]
    for finger in ("Index", "Middle", "Ring", "Pinky", "Thumb"):
        joints = [at(f"Hand{finger}{i}") for i in (1, 2, 3)]
        tip = joints[2] + (joints[2] - joints[1]) * 0.85
        adds.append(Cone(side + "Hand", at("Hand") + (joints[0] - at("Hand")) * 0.45, joints[0], 0.010, 0.0085))
        for i, (a, b, ra, rb) in enumerate(zip(joints, joints[1:] + [tip], (0.0088, 0.0075, 0.0066), (0.0075, 0.0066, 0.005))):
            adds.append(Cone(f"{side}Hand{finger}{i + 1}", a, b, ra, rb))
    return adds, [], []


def head_shapes(features):
    adds = [
        Ball("Head", (0, 1.707, 0.008), (0.078, 0.094, 0.093)),
        Cone("Head", (-0.052, 1.707, 0.079), (0.052, 1.707, 0.079), 0.017),  # brow
        Cone("Head", (-0.030, 1.644, 0.062), (0.030, 1.644, 0.062), 0.027),  # upper jaw
        Cone("Neck", (0, 1.55, -0.005), (0, 1.66, -0.005), 0.038),
    ]
    cuts = []
    for s in (1, -1):
        adds.append(Ball("Head", (s * 0.052, 1.664, 0.066), 0.022))  # cheek bone
        cuts.append(Ball("Head", (s * 0.033, 1.683, 0.100), (0.025, 0.022, 0.033)))  # eye socket
        cuts.append(Ball("Head", (s * 0.070, 1.630, 0.070), (0.024, 0.026, 0.030)))  # hollow cheek
    cuts.append(Ball("Head", (0, 1.653, 0.098), (0.010, 0.017, 0.022)))  # no nose
    cuts.append(Ball("Head", (0, 1.600, 0.075), (0.047, 0.030, 0.065)))  # roof of the mouth
    wounds = []
    if "cheek" in features:
        wounds.append(Ball("Head", (0.058, 1.632, 0.064), (0.030, 0.028, 0.040)))
    if "scream" in features:  # the mouth torn wide, both cheeks split
        wounds += [Ball("Head", (s * 0.055, 1.628, 0.060), (0.034, 0.034, 0.046)) for s in (1, -1)]
        cuts.append(Ball("Head", (0, 1.585, 0.070), (0.052, 0.046, 0.068)))
    return adds, cuts + wounds, wounds


def jaw_shapes(features):
    adds = []
    for s in (1, -1):
        adds.append(Cone("Jaw", (s * 0.058, 1.645, 0.012), (s * 0.044, 1.566, 0.040), 0.014, 0.014))
        if not (s == 1 and "cheek" in features):
            adds.append(Cone("Jaw", (s * 0.044, 1.566, 0.040), (s * 0.020, 1.541, 0.088), 0.014, 0.013))
    adds.append(Cone("Jaw", (-0.022, 1.541, 0.088), (0.022, 1.541, 0.088), 0.014))
    adds.append(Ball("Jaw", (0, 1.556, 0.050), (0.040, 0.011, 0.040)))  # floor of the mouth
    if "scream" in features:
        for a in adds:
            if isinstance(a, Cone):
                a.__init__(a.bone, drop_jaw(a.a), drop_jaw(a.b), a.ra * 0.9, a.rb * 0.9)
            else:
                a.__init__(a.bone, drop_jaw(a.c), a.r)
    return adds, [], []


def drop_jaw(p):
    """The screamer's jaw hangs torn from its hinge, open further than bone allows."""
    hinge = np.array((0, 1.645, 0.012))
    angle = np.radians(24)
    x, y, z = np.moveaxis(np.asarray(p, float) - hinge, -1, 0)
    y, z = y * np.cos(angle) - z * np.sin(angle), y * np.sin(angle) + z * np.cos(angle)
    return hinge + np.stack([x, y - 0.012, z], -1)


def vest_shapes():
    """(shapes, cuts) of the riot zombie's vest."""
    vest = [
        Block("Spine2", (0, 1.365, -0.010), (0.200, 0.115, 0.165)),
        Block("Spine1", (0, 1.245, -0.008), (0.192, 0.080, 0.160)),
        Block("Spine", (0, 1.135, -0.004), (0.184, 0.075, 0.152)),
    ]
    vest_cuts = [Ball("Spine2", (0, 1.535, 0.010), (0.085, 0.095, 0.095))]
    vest_cuts += [Ball("Spine2", (s * 0.238, 1.405, -0.010), (0.075, 0.105, 0.085)) for s in (1, -1)]
    return vest, vest_cuts


def sheet(grid, broken=lambda j, i: False):
    """A thin curved plate, both its sides, through a grid of points: rows of (x, y, z)."""
    grid = np.array(grid, float)
    up, across = grid.shape[:2]
    v = grid.reshape(-1, 3)
    f = []
    for j in range(up - 1):
        for i in range(across - 1):
            if not broken(j, i):
                a = j * across + i
                f += [(a, a + 1, a + across + 1), (a, a + across + 1, a + across)]
    n = len(v)
    # The back lies a little behind: two faces on one spot cannot be simplified for the far mesh.
    behind = v - 0.004 * vertex_normals(v, np.array(f))
    return np.concatenate([v, behind]), np.array(f + [(c + n, b + n, a + n) for a, b, c in f])


def helmet():
    """A big round shell, open at the face, that flares into a guard down the back of the neck."""
    around, down = 20, 7
    v, f = [], []
    for layer in (1.0, 0.94):
        base = len(v)
        for i in range(around):
            angle = i / around * 2 * np.pi
            front = np.clip((np.cos(angle) - 0.30) / 0.25, 0, 1)
            back = np.clip(-np.cos(angle) * 1.6, 0, 1)
            rim = 1.590 + 0.190 * front - 0.055 * back
            for j in range(down + 1):
                # From the crown to the rim; below its widest it drops straight, then flares.
                y = 1.888 + (rim - 1.888) * np.sin(np.pi / 2 * j / down) ** 1.35
                out = np.sqrt(max(0.0, 1 - max(0.0, (y - 1.725) / 0.163) ** 2)) * layer
                out += 0.22 * back * np.clip((1.640 - y) / 0.10, 0, 1)
                v.append((np.sin(angle) * 0.153 * out, y - 0.004 * (layer < 1), -0.012 + np.cos(angle) * 0.172 * out))
        for i in range(around):
            for j in range(down):
                a, b = base + i * (down + 1) + j, base + (i + 1) % around * (down + 1) + j
                quad = [(a, a + 1, b + 1), (a, b + 1, b)]
                f += quad if layer == 1.0 else [t[::-1] for t in quad]
    n = around * (down + 1)
    for i in range(around):  # the rim's thickness
        a, b = i * (down + 1) + down, (i + 1) % around * (down + 1) + down
        f += [(a, a + n, b + n), (a, b + n, b)]
    return np.array(v), np.array(f)


def collar():
    """Stands up round the neck, open at the throat."""
    return sheet([[(np.sin(a) * out, y - 0.02 * np.cos(a), -0.012 + np.cos(a) * out) for a in np.radians(np.linspace(28, 332, 13))]
                  for y, out in ((1.445, 0.125), (1.500, 0.118), (1.548, 0.132))])


def shoulder_pad(s, broken):
    """A round cap over the shoulder; the arm swings under it."""
    c, r = np.array((s * 0.205, 1.425, -0.010)), np.array((0.098, 0.085, 0.108))
    return sheet([[c + r * (s * np.sin(a) * np.cos(b), np.cos(a), s * np.sin(a) * np.sin(b)) for b in np.radians(np.linspace(-115, 115, 8))]
                  for a in np.radians((4, 38, 72, 104))], broken)


def limb_guard(a, b, start, end, radius, facing, broken):
    """A curved plate strapped to the `facing` side of the limb from `a` to `b`."""
    a, b = AT[a], AT[b]
    along = (b - a) / np.linalg.norm(b - a)
    out = np.array(facing, float)
    out = (out - along * (out @ along)) / np.linalg.norm(out - along * (out @ along))
    side = np.cross(along, out)
    return sheet([[a + (b - a) * t + radius * (1.12 - 0.25 * t) * (np.cos(w) * out + np.sin(w) * side) for w in np.radians(np.linspace(-80, 80, 6))]
                  for t in np.linspace(start, end, 5)], broken)


def gown(rng):
    """(vertices, triangles, joints, weights) of the screamer's gown from the waist down: one
    piece, for loose strips vanish from the light body. Its hem goes with the legs."""
    around, rows = 20, 6
    hem = rng.uniform(0.30, 0.52, around)
    v, f = [], []
    for layer in (1.0, 0.97):
        base = len(v)
        for j in range(rows + 1):
            t = j / rows
            for i in range(around):
                angle = i / around * 2 * np.pi
                fold = 1 + 0.10 * t * np.sin(angle * 7 + 1.0)
                y = 1.09 + (hem[i] - 1.09) * t
                v.append((np.sin(angle) * (0.136 + 0.064 * t**0.6) * fold * layer, y,
                          -0.006 + np.cos(angle) * (0.108 + 0.070 * t**0.6) * fold * layer))
        for j in range(rows):
            for i in range(around):
                if j == rows - 1 and i % 7 == 3:  # torn
                    continue
                a, b = base + j * around + i, base + j * around + (i + 1) % around
                quad = [(a, a + around, b + around), (a, b + around, b)]
                f += quad if layer == 1.0 else [q[::-1] for q in quad]
    v = np.array(v)
    joints, weight = np.zeros((len(v), 4), int), np.zeros((len(v), 4))
    joints[:, :3] = [NAMES.index(n) for n in ("Hips", "LeftUpLeg", "RightUpLeg")]
    legs = 0.75 * np.clip((0.95 - v[:, 1]) / 0.35, 0, 1)
    left = np.clip(0.5 + v[:, 0] / 0.16, 0, 1)
    weight[:, 0], weight[:, 1], weight[:, 2] = 1 - legs, legs * left, legs * (1 - left)
    return v, np.array(f), joints, weight


def block(centre, size, bevel=0.010):
    """A box with its front and back edges cut back."""
    c, h = np.array(centre, float), np.array(size, float) / 2
    corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
    v, f = [], []
    for z, inset in ((-1, bevel), (-0.5, 0), (0.5, 0), (1, bevel)):
        v += [c + (x * (h[0] - inset), y * (h[1] - inset), z * h[2]) for x, y in corners]
    for ring in range(3):
        for i in range(4):
            a, b = ring * 4 + i, ring * 4 + (i + 1) % 4
            f += [(a, b, b + 4), (a, b + 4, a + 4)]
    f += [(0, 2, 1), (0, 3, 2), (12, 13, 14), (12, 14, 15)]
    return np.array(v), np.array(f)


def visor():
    """The face shield, standing off the helmet, one corner of it smashed out."""
    across, up = 12, 4
    rows = []
    for j in range(up + 1):
        out = 1.0 - 0.7 * max(0.0, 0.3 - j / up) ** 2
        rows.append([(np.sin(a) * out * 0.164, 1.580 + 0.215 * j / up, -0.012 + np.cos(a) * out * 0.190)
                     for a in np.radians(np.linspace(-72, 72, across + 1))])
    return sheet(rows, lambda j, i: i > 7 and j < 3 - i % 2)


def gut_strands(rng):
    """(vertices, triangles, joints, weights) of the crawler's guts, which bend with its gut bones."""
    out = []
    for side, s in (("Left", 1), ("Right", -1)):
        chain = [NAMES.index("Hips")] + [NAMES.index(side + bone) for bone in GUT_BONES]
        for strand, (radius, end) in enumerate(((0.029, 0.39), (0.021, 0.50))):
            y = np.linspace(1.045, end, 24 - 6 * strand)
            wave = rng.uniform(0, 6)
            x = s * 0.045 + (0.014 + 0.006 * strand) * np.sin(y * 42 + wave) + 0.016 * strand
            z = 0.030 - 0.006 * np.abs(np.sin(y * 31 + wave)) - 0.012 * strand
            lumps = radius * (0.82 + 0.22 * np.sin(y * 95 + wave)) * np.clip((y - end) / 0.02 + 0.25, 0, 1)
            v, f = tube(np.stack([x, y, z], 1), np.maximum(lumps, 0.002), 6)
            # Each vertex follows the run of gut it lies on, handing over to the next round the joint.
            at = (1.0 - v[:, 1]) / 0.15 + 0.5
            low = np.floor(at).astype(int)
            blend = np.clip((at - low - 0.25) / 0.5, 0, 1)
            joints, weight = np.zeros((len(v), 4), int), np.zeros((len(v), 4))
            joints[:, 0], joints[:, 1] = (np.take(chain, np.clip(low + n, 0, len(chain) - 1)) for n in (0, 1))
            weight[:, 0], weight[:, 1] = 1 - blend, blend
            out.append((v, f, joints, weight))
    return out


def extras(female, features, wound, rng):
    """(vertices, triangles, tag, bone) for everything that is not the smooth body."""
    out = []

    def add(shape, tag, bone):
        out.append((*shape, tag, bone))

    # teeth
    for jaw, y, way, bone in ((0.080, 1.630, -1, "Head"), (0.094, 1.552, 1, "Jaw")):
        for i, x in enumerate(np.linspace(-0.031, 0.031, 10)):
            if rng.random() < 0.12:
                continue
            z = jaw + 0.012 - 24 * x * x
            length = 0.012 + 0.014 * rng.random() + 0.008 * (i in (2, 7))
            add(tube([(x, y, z), (x * 1.04, y + way * length, z + 0.004)], [0.0038, 0.0004], 4), TOOTH, bone)
    add(tube([(0, 1.566, 0.035), (0.004, 1.556, 0.085), (0.012, 1.528, 0.108), (0.018, 1.490, 0.104), (0.014, 1.462, 0.108)],
             [0.017, 0.016, 0.013, 0.010, 0.003]), GORE, "Jaw")  # tongue
    for s in (1, -1):
        add(tube([(s * 0.033, 1.683, 0.072), (s * 0.033, 1.683, 0.087)], [0.0105, 0.0035], 8), EYE, "Head")
    for side, s in (("Left", 1), ("Right", -1)):  # claws
        for finger in ("Index", "Middle", "Ring", "Pinky", "Thumb"):
            a, b = AT[f"{side}Hand{finger}2"], AT[f"{side}Hand{finger}3"]
            tip = b + (b - a) * 0.85
            way = (b - a) / np.linalg.norm(b - a)
            add(tube([tip - way * 0.008, tip + way * 0.022, tip + way * 0.040 + (-s * 0.008, -0.002, 0.008)], [0.0060, 0.0036, 0.0004], 4),
                NAIL, f"{side}Hand{finger}3")
    if "ribs" in features:  # bare ribs across the hole
        for i, y in enumerate((1.335, 1.296, 1.258, 1.222)):
            add(tube([(wound * 0.012, y - 0.018, 0.084), (wound * 0.060, y - 0.006, 0.096), (wound * 0.108, y + 0.004, 0.075),
                      (wound * 0.140, y + 0.012, 0.030)], [0.0085, 0.0090, 0.0085, 0.0070], 5), BONE, "Spine2" if i < 2 else "Spine1")
    if wound and "ribs" not in features:  # torn muscle across the hole
        for i in range(5):
            y = 1.33 - 0.022 * i
            add(tube([(wound * 0.022, y + rng.uniform(-0.01, 0.02), 0.078), (wound * 0.078, y - 0.012, 0.070),
                      (wound * 0.132, y + rng.uniform(-0.02, 0.01), 0.048)], [0.006, rng.uniform(0.006, 0.011), 0.004], 5), GORE, "Spine2")
    if "gut" in features:
        for n in range(3):
            x = 0.01 + 0.025 * n
            path = [(x, 1.14, 0.02), (x + 0.02, 1.09 - 0.02 * n, 0.105), (x - 0.03, 0.99 - 0.05 * n, 0.125),
                    (x + 0.035, 0.93 - 0.06 * n, 0.118), (x + 0.01, 1.04 - 0.02 * n, 0.085)]
            add(tube(smooth_path(path, 3), 0.017 - 0.002 * n, 5), GORE, "Spine" if n == 0 else "Hips")
    if "spikes" in features:
        for i, y in enumerate((1.17, 1.24, 1.31, 1.38, 1.44)):
            bone = "Spine" if y < 1.2 else "Spine1" if y < 1.3 else "Spine2"
            length = 0.07 + 0.035 * (i % 2)
            add(tube([(0, y, -0.08), (0.004, y + 0.02, -0.14), (0.01, y + 0.055, -0.14 - length * 0.6)], [0.020, 0.012, 0.001]), BONE, bone)
    if "armbone" in features:  # the flesh of one forearm torn off the bone
        a, b = AT["LeftForeArm"], AT["LeftHand"]
        for off, r in (((0.026, 0, 0.012), 0.0095), ((0.022, 0, -0.016), 0.0075)):
            add(tube([a + (b - a) * 0.12 + np.array(off) * 0.7, a + (b - a) * 0.5 + off, a + (b - a) * 0.88 + np.array(off) * 0.6], r), BONE, "LeftForeArm")
        add(tube([a + (b - a) * 0.3 + (0.020, 0, 0), a + (b - a) * 0.55 + (0.030, -0.02, 0.01), a + (b - a) * 0.6 + (0.032, -0.09, 0.012)],
                 [0.009, 0.005, 0.001]), GORE, "LeftForeArm")
    if "elbow" in features:  # a broken bone through the elbow
        e = AT["RightForeArm"]
        add(tube([e + (0.0, 0.01, -0.01), e + (-0.03, -0.01, -0.07), e + (-0.04, -0.015, -0.11)], [0.016, 0.013, 0.002]), BONE, "RightArm")
    if "hair" in features:
        for _ in range(56):
            around = rng.uniform(np.pi * 0.62, np.pi * 2.38)  # leave the face clear
            up = rng.uniform(0.35, 1.35)
            root = np.array((0.078 * np.cos(up) * np.sin(around), 1.707 + 0.092 * np.sin(up), 0.008 + 0.090 * np.cos(up) * np.cos(around)))
            out_way = root - (0, 1.707, 0.008)
            out_way /= np.linalg.norm(out_way)
            length = rng.uniform(0.14, 0.34)
            p1 = root + out_way * 0.022
            p2 = p1 + (out_way[0] * 0.02, -length * 0.45, out_way[2] * 0.015)
            p3 = p2 + (rng.uniform(-0.02, 0.02), -length * 0.55, rng.uniform(-0.02, 0.02))
            add(tube([root, p1, p2, p3], [0.0070, 0.0065, 0.0040, 0.0006], 3), HAIR, "Head")
    if "scream" in features:
        out = [(drop_jaw(v) if bone == "Jaw" else v, f, tag, bone) for v, f, tag, bone in out]
    if "stump" in features:
        add(tube([(0, 1.075, -0.045), (0.004, 1.02, -0.052), (0.010, 0.975, -0.050), (0.012, 0.935, -0.044)], [0.022, 0.024, 0.021, 0.012], 6), BONE, "Hips")
        for i in range(3):  # knobs of the bare spine
            add(tube([(0.004, 1.015 - 0.032 * i, -0.060), (0.005, 1.010 - 0.032 * i, -0.082)], [0.014, 0.005], 5), BONE, "Hips")
        for i in range(9):  # rags of skin and muscle
            angle = i / 9 * 2 * np.pi
            x, z = 0.098 * np.sin(angle), 0.066 * np.cos(angle)
            low = rng.uniform(0.90, 0.96)
            add(tube([(x, 1.05, z), (x * 1.04, 0.99, z * 0.98), (x * rng.uniform(0.8, 1.1), low, z * 0.8)], [0.017, 0.013, 0.002], 4), GORE, "Hips")
    if "belly" in features:
        for _ in range(26):  # boils
            around, up = rng.uniform(-1.9, 1.9), rng.uniform(-0.7, 1.0)
            way = np.array((np.cos(up) * np.sin(around), np.sin(up), np.cos(up) * np.cos(around)))
            root = (0, 1.120, 0.120) + way * (0.242, 0.237, 0.247)
            size = rng.uniform(0.010, 0.026)
            add(tube([root - way * size, root + way * size * 0.35, root + way * size * 0.9], [size, size * 0.85, size * 0.3], 6), BOIL, "Spine")
        for x, y, z, size in ((0.10, 1.50, -0.06, 0.030), (-0.13, 1.47, 0.01, 0.022), (0.05, 1.56, 0.07, 0.020), (-0.05, 1.42, 0.135, 0.018)):
            add(tube([(x * 0.8, y - 0.01, z * 0.8), (x, y, z), (x * 1.08, y + 0.008, z * 1.15)], [size, size * 0.9, size * 0.3], 6), BOIL, "Spine2")
    if "riot" in features:
        add(block((0, 1.345, 0.162), (0.285, 0.215, 0.044)), PLATE, "Spine2")
        add(block((0, 1.335, -0.182), (0.290, 0.250, 0.044)), PLATE, "Spine2")
        for x in (-0.100, 0.0, 0.100):
            add(block((x, 1.135, 0.160), (0.080, 0.105, 0.056)), PLATE, "Spine")
        add(collar(), VEST, "Spine2")
        add(shoulder_pad(1, lambda j, i: False), GUARD, "LeftArm")
        add(shoulder_pad(-1, lambda j, i: j == 2 and i > 3 or i == 6 and j > 0), GUARD, "RightArm")
        # Small, and the right ones mostly gone: the limbs are where it can be hurt.
        add(limb_guard("LeftForeArm", "LeftHand", 0.15, 0.80, 0.060, (1, 0, 0), lambda j, i: j == 3 and i < 3), GUARD, "LeftForeArm")
        add(limb_guard("RightForeArm", "RightHand", 0.10, 0.42, 0.060, (-1, 0, 0), lambda j, i: j == 3 and i > 1), GUARD, "RightForeArm")
        add(limb_guard("LeftLeg", "LeftFoot", 0.42, 0.80, 0.082, (0, 0, 1), lambda j, i: j == 0 and i < 3), GUARD, "LeftLeg")
        add(limb_guard("RightLeg", "RightFoot", 0.0, 0.72, 0.082, (0, 0, 1), lambda j, i: j == 3 and i > 2), GUARD, "RightLeg")
        add(visor(), VISOR, "Head")
        add(helmet(), HELMET, "Head")
    # torn strips of cloth hanging from the clothes
    if "skirt" in features:
        for n in range(18):
            angle = n / 18 * 2 * np.pi
            x, z = np.sin(angle), np.cos(angle)
            end = rng.uniform(0.50, 0.74)
            path = [(x * 0.118, 1.04, z * 0.088 - 0.006), (x * 0.152, 0.90, z * 0.118), (x * 0.168, end, z * 0.128)]
            add(flat_strip(path, 0.072, rng), CLOTH, "Hips" if abs(x) < 0.3 else "LeftUpLeg" if x > 0 else "RightUpLeg")
    if "shirt" in features:
        for _ in range(5):
            x = rng.uniform(-0.12, 0.12)
            z = 0.098 if rng.random() < 0.6 else -0.105
            path = [(x, 1.10, z), (x * 1.05, 1.02, z * 1.12), (x * 1.1, rng.uniform(0.86, 0.98), z * 1.15)]
            add(flat_strip(path, 0.040, rng), CLOTH, "Spine")
    return out


def smooth_path(points, steps=4):
    points = np.array(points, float)
    t = np.linspace(0, len(points) - 1, (len(points) - 1) * steps + 1)
    padded = np.concatenate([points[:1], points, points[-1:]])
    out = []
    for v in t:
        i = min(int(v), len(points) - 2)
        f = v - i
        p0, p1, p2, p3 = padded[i:i + 4]
        out.append(0.5 * (2 * p1 + (p2 - p0) * f + (2 * p0 - 5 * p1 + 4 * p2 - p3) * f**2 + (3 * p1 - p0 - 3 * p2 + p3) * f**3))
    return np.array(out)


def flat_strip(path, width, rng):
    """A ragged two-sided strip of cloth down `path`."""
    path = np.array(path, float)
    v, f = [], []
    for i, p in enumerate(path):
        side = np.cross((0, 1, 0), (p[0], 0, p[2]))
        side /= np.linalg.norm(side)
        w = width * (1 - 0.3 * i) * rng.uniform(0.7, 1.15) / 2
        v += [p - side * w, p + side * w + (0, rng.uniform(-0.03, 0.02) * (i == len(path) - 1), 0)]
    for i in range(len(path) - 1):
        a = 2 * i
        f += [(a, a + 2, a + 3), (a, a + 3, a + 1)]
    n = len(v)
    f += [(c + n, b + n, a + n) for a, b, c in f]
    return np.array(v + v), np.array(f)


# --- weights -----------------------------------------------------------------------------------


def neighbours(bone):
    parent = BONES[bone][0]
    near = {bone, parent} | {n for n, (p, _) in BONES.items() if p == bone}
    return near - {None}


def weights(v, shapes):
    """Each vertex follows the bone whose shape it lies on, blended into that bone's neighbours."""
    used = sorted({s.bone for s in shapes}, key=NAMES.index)
    d = np.stack([np.min([s.sdf(v) for s in shapes if s.bone == b], 0) for b in used], 1)
    nearest = d.argmin(1)
    allowed = np.array([[b in neighbours(a) for b in used] for a in used])
    w = np.exp(-np.maximum(d - d.min(1, keepdims=True), 0) / 0.016) * allowed[nearest]
    full = np.zeros((len(v), len(NAMES)))
    full[:, [NAMES.index(b) for b in used]] = w
    joints = np.argsort(full, 1)[:, ::-1][:, :4]
    top = np.take_along_axis(full, joints, 1)
    top[top < 0.02 * top[:, :1]] = 0
    return joints, top / top.sum(1, keepdims=True)


# --- painting ----------------------------------------------------------------------------------


def noise(p, scale, seed):
    """Value noise, 0 to 1."""
    q = p * scale + seed * 17.13
    i = np.floor(q).astype(np.int64)
    f = q - i
    f = f * f * (3 - 2 * f)
    out = 0
    for corner in range(8):
        o = np.array([(corner >> k) & 1 for k in range(3)])
        c = i + o
        h = (c[..., 0] * 374761393 + c[..., 1] * 668265263 + c[..., 2] * 2147483647) & 0xFFFFFFFF
        h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
        weight = np.prod(np.where(o, f, 1 - f), -1)
        out = out + weight * ((h ^ (h >> 16)) & 0xFFFF) / 65535.0
    return out


def blend(colour, other, amount):
    return colour + (np.array(other, float) - colour) * np.clip(amount, 0, 1)[:, None]


def paint(p, tag, spec, seed, wounds, occlusion):
    female, _, _, _, features, skin, shirt, trousers = spec
    x, y, z = p.T
    broad, mid, fine = noise(p, 14, seed), noise(p, 45, seed + 1), noise(p, 170, seed + 2)
    c = np.tile(np.array(skin, float), (len(p), 1))
    c = blend(c, (86, 70, 92), (broad - 0.55) * 2.2)  # bruising
    c = blend(c, (74, 92, 56), (noise(p, 9, seed + 3) - 0.57) * 2.4)  # rot
    vein = 1 - np.abs(noise(p + (mid[:, None] - 0.5) * 0.02, 42, seed + 4) - 0.5) * 34
    c = blend(c, (54, 44, 70), vein * (noise(p, 8, seed + 5) > 0.55) * 0.5)
    c = blend(c, (40, 30, 26), (mid - 0.68) * 3.0)  # grime
    c = blend(c, (176, 170, 150), (fine - 0.80) * 1.5)
    c *= (0.80 + 0.40 * noise(p * (1, 2.2, 1), 75, seed + 11))[:, None]  # leathery creases
    sore = noise(p, 55, seed + 12)
    c = blend(c, (92, 30, 26), (sore - 0.79) * 7 * (broad > 0.5))  # open sores

    flesh = tag == FLESH
    edge = (noise(p, 24, seed + 6) - 0.5) * 0.09 + (noise(p, 80, seed + 7) - 0.5) * 0.03
    holes = noise(p * (1.6, 0.6, 1.6), 17, seed + 8) + (fine - 0.5) * 0.25 > 0.73
    weave = 0.82 + 0.36 * fine[:, None]
    arm = np.abs(x) > 0.175 + 0.20 * np.maximum(1.30 - y, 0) + 0.03 * ("belly" in features)
    if "belly" in features:  # skin stretched thin over the swelling: shiny, blotched, veined
        tight = np.clip(1.25 - np.linalg.norm((p - (0, 1.12, 0.12)) / (0.25, 0.245, 0.255), axis=1), 0, 0.3) / 0.3 * flesh * ~arm
        c = blend(c, (178, 172, 118), tight * 0.75)
        c = blend(c, (112, 54, 78), tight * (broad - 0.45) * 3.2)
        c = blend(c, (62, 84, 48), tight * (noise(p, 11, seed + 20) - 0.58) * 4)
        net = 1 - np.abs(noise(p + (mid[:, None] - 0.5) * 0.03, 26, seed + 21) - 0.5) * 26
        c = blend(c, (60, 24, 52), tight * net * 0.85)
        split = 1 - np.abs(noise(p * (2.2, 0.55, 1.0), 22, seed + 22) - 0.5) * 40  # the skin starting to give
        c = blend(c, (150, 30, 30), tight * split * (y < 1.12))
    if "trousers" in features:
        leg = flesh & ~arm & (y + edge < 1.035) & (y + edge * 2.5 > 0.30 + 0.12 * (x > 0))
        leg &= ~holes
        if "belly" in features:  # pushed down by the belly
            leg &= y + 0.9 * np.maximum(z, 0) < 0.99
        if "riot" in features:  # torn off above the knee, one higher than the other
            leg &= y + edge * 2 > 0.60 + 0.12 * (x > 0)
        c[leg] = (np.array(trousers, float) * weave)[leg]
    elif "skirt" in features:
        hips = flesh & ~arm & (y + edge < 1.04) & (y + edge * 2 > 0.82)
        c[hips] = (np.array(trousers, float) * weave)[hips]
    if "shirt" in features:
        sleeve = arm & (y + edge * 2 > 1.20 - 0.1 * (x < 0))
        top = flesh & (y + edge > 1.06) & (y < 1.475 - 0.05 * np.maximum(z, 0) * 10 + edge * 0.4) & (~arm | sleeve) & ~holes
        c[top] = (np.array(shirt, float) * weave)[top]
    if female and "shirt" not in features:
        band = flesh & ~arm & (np.abs(y - 1.315 + edge * 0.4) < 0.045)
        c[band] = (np.array(trousers, float) * weave)[band]

    c = blend(c, (58, 16, 10), (noise(p * (1, 0.45, 1), 24, seed + 13) + (fine - 0.5) * 0.4 - 0.72) * 5)  # old blood, on skin and cloth
    for w in wounds:
        d = (np.linalg.norm((p - w.c) / w.r, axis=1) - 1) * w.r.min() + edge * 0.25
        c = blend(c, (58, 8, 10), (0.030 - d) * 70)  # bruised, black rim
        raw = np.clip((0.008 - d) * 160, 0, 1) * flesh
        meat = np.array((132, 24, 22)) + (mid[:, None] - 0.5) * (150, 40, 34) + (fine[:, None] - 0.5) * (70, 30, 24)
        c = c + (meat - c) * raw[:, None]
        streak = noise(p * (1, 0.09, 1), 75, seed + 9)  # blood running down from it
        below = (np.abs(x - w.c[0]) < w.r[0] * 1.1) & (y < w.c[1]) & (z * w.c[2] > 0)
        run = np.clip((streak - 0.55) * 5, 0, 1) * np.clip(1 - (w.c[1] - y) / 0.42, 0, 1) * below
        c = blend(c, (62, 4, 6), run)

    # blood round the mouth, down the neck and chest
    mouth = np.clip(1 - np.linalg.norm((p - (0, 1.58, 0.085)) / (0.085, 0.085, 0.09), axis=1), 0, 1)
    c = blend(c, (70, 6, 6), mouth * 2.4 * (0.4 + mid))
    drip = (noise(p * (1, 0.08, 1), 90, seed + 10) - 0.52) * 6
    c = blend(c, (64, 6, 6), drip * (np.abs(x) < 0.07) * (z > 0.02) * np.clip((y - 1.20) * 5, 0, 1) * (y < 1.58))
    # hands dipped in it
    c = blend(c, (62, 10, 8), ((0.90 - y) * 9) * (np.abs(x) > 0.27) * (mid * 2.2 - 0.45))
    # black round the eyes
    for s in (1, -1):
        eye = np.clip(1.75 - np.linalg.norm((p - (s * 0.033, 1.683, 0.085)) / 0.027, axis=1), 0, 1)
        c = blend(c, (24, 8, 10), eye)

    solid = {
        BONE: (np.array((196, 180, 138)), (128, 40, 24), 0.55),
        TOOTH: (np.array((188, 166, 108)), (90, 30, 14), 0.45),
        GORE: (np.array((124, 34, 40)), (52, 2, 8), 0.45),
        HAIR: (np.array((34, 27, 22)), (8, 6, 5), 0.5),
        NAIL: (np.array((66, 54, 36)), (28, 6, 4), 0.5),
        HELMET: (np.array((206, 208, 200)), (96, 88, 74), 0.70),
        VISOR: (np.array((62, 80, 94)), (40, 44, 48), 0.75),
        VEST: (np.array((34, 36, 40)), (14, 14, 16), 0.55),
        PLATE: (np.array((52, 55, 60)), (24, 22, 22), 0.60),
        GUARD: (np.array((58, 62, 70)), (28, 26, 26), 0.62),
        GUT: (np.array((172, 20, 24)), (92, 3, 10), 0.52),
        BOIL: (np.array((206, 186, 96)), (150, 44, 40), 0.55),
    }
    for t, (base, dark, at) in solid.items():
        m = tag == t
        c[m] = blend(np.tile(base.astype(float), (m.sum(), 1)), dark, (mid[m] - at) * 4)
        c[m] *= (0.85 + 0.3 * fine[m])[:, None]
    if "riot" in features:  # reflective bands, no badge and no name
        band = np.isin(tag, (VEST, PLATE)) & (np.abs(y - 1.345) < 0.030) & ~((x < -0.05) & (z > 0) & (x > -0.09))
        c[band] = np.array((222, 224, 208)) * (0.8 + 0.3 * fine[band])[:, None]
        glass = tag == VISOR  # light sliding over the shield, and its bright edge
        glint = np.clip(1 - np.abs(((x * 0.8 + y) * 9) % 1 - 0.5) * 5, 0, 1) + (y > 1.782)
        c = blend(c, (186, 202, 210), glint * glass * 0.8)
        gore = np.clip((noise(p * (1, 0.5, 1), 15, seed + 23) - 0.66) * 5, 0, 0.9) * np.isin(tag, (VEST, PLATE, HELMET, VISOR, GUARD))
        c = blend(c, (66, 10, 8), gore)
        boots = flesh & (y < 0.24 + edge * 0.3)
        c[boots] = (np.array((30, 29, 31)) * weave)[boots]
    # Wet: long glints on the guts.
    c = blend(c, (222, 112, 104), (noise(p * (3, 0.5, 3), 120, seed + 24) - 0.66) * 6 * (tag == GUT))
    if "mud" in features:  # caked with the ground it drags itself over
        c = blend(c, (52, 46, 28), (noise(p, 20, seed + 25) - 0.42) * 4 * np.isin(tag, (FLESH, BONE)))
    m = tag == CLOTH
    c[m] = blend(np.tile(np.array(trousers if "skirt" in features else shirt, float), (m.sum(), 1)), (54, 8, 8), (broad[m] - 0.55) * 4)
    c[m] *= weave[m]
    c[tag == EYE] = (226, 214, 170)

    shade = np.where(tag == EYE, 1.0, 0.30 + 0.70 * occlusion)
    return np.clip(c * shade[:, None], 0, 255).astype(np.uint8)


def occlusion_at(p, n, groups):
    """How open each point is, 0 to 1, from the distance field just off the surface."""
    seen = np.ones(len(p))
    for distance, weight in ((0.012, 0.55), (0.030, 0.45)):
        q = p + n * distance
        d = np.full(len(q), 1.0)
        for adds, cuts, k in groups:
            lo = np.min([s.lo for s in adds], 0) - 0.1
            hi = np.max([s.hi for s in adds], 0) + 0.1
            near = np.all((q > lo) & (q < hi), 1)
            d[near] = np.minimum(d[near], field(q[near], adds, cuts, k))
        seen -= weight * np.clip(1 - d / distance, 0, 1)
    return np.clip(seen, 0, 1)


def vertex_normals(v, f):
    face = np.cross(v[f[:, 1]] - v[f[:, 0]], v[f[:, 2]] - v[f[:, 0]])
    n = np.zeros_like(v)
    for k in range(3):
        np.add.at(n, f[:, k], face)
    length = np.linalg.norm(n, axis=1, keepdims=True)
    return np.where(length > 1e-12, n / np.maximum(length, 1e-12), (0.0, 1.0, 0.0))


def bake(pos, nor, uv, tris, tags, size, spec, seed, wounds, groups):
    """Paints the texture: finds the point on the body under every texel and colours it."""
    where, normal, tag, pixel = [], [], [], []
    px = uv * size
    for t, idx in enumerate(tris):
        a, b, c = px[idx]
        lo = np.clip(np.floor(np.minimum(np.minimum(a, b), c)).astype(int), 0, size - 1)
        hi = np.clip(np.ceil(np.maximum(np.maximum(a, b), c)).astype(int), 0, size - 1)
        gx, gy = np.meshgrid(np.arange(lo[0], hi[0] + 1), np.arange(lo[1], hi[1] + 1))
        d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
        if abs(d) < 1e-12:
            continue
        x, y = gx + 0.5 - c[0], gy + 0.5 - c[1]
        u = ((b[1] - c[1]) * x + (c[0] - b[0]) * y) / d
        v = ((c[1] - a[1]) * x + (a[0] - c[0]) * y) / d
        w = np.stack([u, v, 1 - u - v], -1)
        inside = (w > -0.02).all(-1)
        w = w[inside]
        where.append(w @ pos[idx])
        normal.append(w @ nor[idx])
        tag.append(np.full(len(w), tags[t]))
        pixel.append(gy[inside] * size + gx[inside])
    where, normal, tag, pixel = map(np.concatenate, (where, normal, tag, pixel))
    normal /= np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-12)
    image = np.zeros((size * size, 3), np.uint8)
    filled = np.zeros(size * size, bool)
    image[pixel] = paint(where, tag, spec, seed, wounds, occlusion_at(where, normal, groups))
    filled[pixel] = True
    image, filled = image.reshape(size, size, 3), filled.reshape(size, size)
    near = distance_transform_edt(~filled, return_distances=False, return_indices=True)
    return image[near[0], near[1]]


def build(name):
    spec = ZOMBIES[name]
    female, girth, hollow, wound, features = spec[:5]
    seed = list(ZOMBIES).index(name) + 1
    rng = np.random.default_rng(seed)

    pos, tris, tags, joints, weight, scale = [], [], [], [], [], []
    wounds, groups = [], []
    count = 0

    def add(v, f, tag, j, w, atlas_scale):
        nonlocal count
        pos.append(v)
        tris.append(f + count)
        tags.append(np.full(len(f), tag))
        joints.append(j)
        weight.append(w)
        scale.append(np.full(len(v), atlas_scale))
        count += len(v)

    # Little of the riot zombie's own trunk and skull shows.
    trunk, skull = (3300, 1300) if "riot" in features else (3600, 1500)
    for (adds, cuts, hurt), k, triangles, atlas_scale, voxel in (
        (body_shapes(female, girth, hollow, wound, features), 0.022, trunk, 1.0, VOXEL),
        (head_shapes(features), 0.010, skull, 2.4, VOXEL),
        (jaw_shapes(features), 0.008, 260, 2.0, VOXEL),
        (hand_shapes("Left", 1), 0.004, 560, 1.4, 0.0028),
        (hand_shapes("Right", -1), 0.004, 560, 1.4, 0.0028),
    ):
        v, f = surface(adds, cuts, k, triangles, voxel)
        add(v, f, FLESH, *weights(v, adds), atlas_scale)
        wounds += hurt
        groups.append((adds, cuts, k))
    if "riot" in features:
        vest, cuts = vest_shapes()
        v, f = surface(vest, cuts, 0.014, 800)
        add(v, f, VEST, *weights(v, vest), 1.0)
    if "stump" in features:
        for v, f, j, w in gut_strands(rng):
            add(v, f, GUT, j, w, 1.0)
    if "scream" in features:
        v, f, j, w = gown(rng)
        add(v, f, CLOTH, j, w, 1.0)
    for v, f, tag, bone in extras(female, features, wound, rng):
        j = np.full((len(v), 4), 0)
        j[:, 0] = NAMES.index(bone)
        w = np.zeros((len(v), 4))
        w[:, 0] = 1
        if tag == PLATE:  # lies on the vest and bends with it
            j, w = weights(v, vest_shapes()[0])
        add(v, f, tag, j, w, 1.6 if tag in (TOOTH, EYE) else 1.0)

    pos, tris, tags, joints, weight, scale = map(np.concatenate, (pos, tris, tags, joints, weight, scale))
    nor = vertex_normals(pos, tris)

    atlas = xatlas.Atlas()
    atlas.add_mesh((pos * scale[:, None]).astype(np.float32), tris.astype(np.uint32), nor.astype(np.float32))
    options = xatlas.PackOptions()
    options.resolution = TEXTURE
    options.padding = 3
    atlas.generate(pack_options=options)
    source, new_tris, uv = atlas[0]
    pos, nor, joints, weight = pos[source], nor[source], joints[source], weight[source]
    tris = new_tris.astype(int)
    image = bake(pos, nor, uv, tris, tags, TEXTURE, spec, seed, wounds, groups)
    return pos, nor, uv, tris, tags, joints, weight, image


# --- the clip ----------------------------------------------------------------------------------


def quat(pitch, yaw, roll):
    """XYZ Euler angles in degrees (the order `shape_joints` reads) as [x, y, z, w]."""
    def axis(i, a):
        q = np.array([0.0, 0.0, 0.0, np.cos(np.radians(a) / 2)])
        q[i] = np.sin(np.radians(a) / 2)
        return q

    def mul(a, b):
        return np.concatenate([a[3] * b[:3] + b[3] * a[:3] + np.cross(a[:3], b[:3]), [a[3] * b[3] - a[:3] @ b[:3]]])

    return mul(mul(axis(0, pitch), axis(1, yaw)), axis(2, roll))


def pose(t):
    """The clip at `t` seconds: a hunched, twitching stance. (pitch, yaw, roll) per bone."""
    phase = 2 * np.pi * t / CLIP_SECONDS
    breathe = np.sin(phase * 2)
    jerk = np.exp(-((t - 2.1) / 0.09) ** 2) - np.exp(-((t - 4.6) / 0.07) ** 2)  # sudden head snaps
    chatter = np.sin(2 * np.pi * t * 6) * np.exp(-((t - 3.4) / 0.35) ** 2)
    turns = {
        "Hips": (6, 3 * np.sin(phase), 0),
        "Spine": (11 + 1.5 * breathe, 0, 2 * np.sin(phase)),
        "Spine1": (9, 3 * np.sin(phase), 0),
        "Spine2": (9 - 2 * breathe, 0, 0),
        "Neck": (10, -6 * jerk, 5 + 3 * np.sin(phase)),
        "Head": (-24 + 3 * jerk, 16 * jerk + 4 * np.sin(phase), 9 + 7 * jerk),
        "Jaw": (9 + 5 * breathe + 13 * chatter, 0, 0),
    }
    for side, s in (("Left", 1), ("Right", -1)):
        sway = np.sin(phase + (0 if s > 0 else 2.2))
        turns[side + "Shoulder"] = (0, -s * 7, s * 4)
        turns[side + "Arm"] = (-31 - 4 * sway - 9 * (s < 0), 0, -s * 6)
        turns[side + "ForeArm"] = (-27 - 7 * sway, -s * 12, 0)
        turns[side + "Hand"] = (12 + 9 * sway, 0, 0)
        for i, finger in enumerate(("Index", "Middle", "Ring", "Pinky")):
            twitch = 7 * np.sin(phase * 5 + i * 1.6 + s)
            turns[f"{side}Hand{finger}1"] = (-6 + twitch, 0, -s * (10 + 3 * i))
            turns[f"{side}Hand{finger}2"] = (twitch * 0.5, 0, -s * (20 + 3 * i))
            turns[f"{side}Hand{finger}3"] = (0, 0, -s * 22)
        turns[side + "UpLeg"] = (-13, 0, s * 2)
        turns[side + "Leg"] = (19, 0, 0)
        turns[side + "Foot"] = (-12, s * 8, 0)
    return turns


# --- the walk cycle ----------------------------------------------------------------------------

SAMPLES = 24
SWING = np.radians(34)


def walk_cycle(p):
    """(pitch, yaw, roll) in radians of each leg bone at `p` (0 to 1) of a two-step cycle."""
    out = {}
    for side, s, at in (("Left", 1, p), ("Right", -1, p + 0.5)):
        a = 2 * np.pi * at
        thigh = -SWING * np.sin(a) - 0.04
        knee = 0.10 + 1.05 * ((1 + np.cos(a)) / 2) ** 3  # folds as the leg swings through
        out["Thigh", side] = (thigh, 0.0, s * 0.02)
        out["Calf", side] = (knee, 0.0, 0.0)
        out["Foot", side] = (-(thigh + knee) * 0.75, s * 0.10, 0.0)
        out["Toe", side] = (-0.35 * max(0.0, -np.sin(a)) * max(0.0, -np.cos(a)), 0.0, 0.0)
    out["Hips", "Centre"] = (0.0, 0.05 * np.sin(2 * np.pi * p), 0.04 * np.cos(2 * np.pi * p))
    return out


def cycle_metres():
    """How far the planted foot travels in one full cycle at full stride."""
    thigh = AT["LeftLeg"] - AT["LeftUpLeg"]
    shin = AT["LeftFoot"] - AT["LeftLeg"]

    def ankle(p):
        cycle = walk_cycle(p)
        a, b = cycle["Thigh", "Left"][0], cycle["Calf", "Left"][0]
        z = lambda v, t: v[1] * np.sin(t) + v[2] * np.cos(t)
        return z(thigh, a) + z(shin, a + b)

    return 2 * (ankle(0.25) - ankle(0.75))


def write_walk(path):
    frames = [walk_cycle(i / SAMPLES) for i in range(SAMPLES)]
    out = [
        "//! A walk cycle shared by every zombie body. GENERATED by `tools/build_zombies.py`",
        "//! (`walk_cycle`); do not edit by hand.",
        "//!",
        "//! Each entry is the turn of a bone away from its rest pose, in the model's frame, as XYZ",
        "//! Euler angles in radians.",
        "",
        "use crate::skeleton::{Joint, Side};",
        "",
        "/// Samples in one cycle (both feet).",
        f"pub const SAMPLES: usize = {SAMPLES};",
        "",
        "/// One bone's turn at each sample of the cycle.",
        "pub type Track = [[f32; 3]; SAMPLES];",
        "",
        "/// Every bone the cycle moves.",
        "pub const TRACKS: &[(Joint, Side, Track)] = &[",
    ]
    for joint, side in frames[0]:
        out.append(f"    (Joint::{joint}, Side::{side}, [")
        for frame in frames:
            out.append("        [" + ", ".join(f"{v + 0.0:.4f}" for v in frame[joint, side]) + "],")
        out.append("    ]),")
    out.append("];")
    path.write_text("\n".join(out) + "\n", newline="\n")
    if shutil.which("rustfmt"):
        subprocess.run(["rustfmt", "--edition", "2024", str(path)], check=True)


# --- glTF --------------------------------------------------------------------------------------


def write_glb(path, name, pos, nor, uv, tris, tags, joints, weight, image):
    blob = bytearray()
    views, accessors = [], []

    def view(data, target=None):
        while len(blob) % 4:
            blob.append(0)
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)} | ({"target": target} if target else {}))
        blob.extend(data)
        return len(views) - 1

    def accessor(array, component, kind, target=None, bounds=False):
        entry = {"bufferView": view(array.tobytes(), target), "componentType": component, "count": len(array), "type": kind}
        if bounds:
            entry["min"] = np.atleast_1d(array.min(0)).tolist()
            entry["max"] = np.atleast_1d(array.max(0)).tolist()
        accessors.append(entry)
        return len(accessors) - 1

    def primitive(material, mask):
        # each gets only its own vertices, or the game would skin the whole body again for the eyes
        used, indices = np.unique(tris[mask], return_inverse=True)
        return {"material": material, "indices": accessor(indices.reshape(-1).astype("<u4"), 5125, "SCALAR", 34963), "attributes": {
            "POSITION": accessor(pos[used].astype("<f4"), 5126, "VEC3", 34962, True),
            "NORMAL": accessor(nor[used].astype("<f4"), 5126, "VEC3", 34962),
            "TEXCOORD_0": accessor(uv[used].astype("<f4"), 5126, "VEC2", 34962),
            "JOINTS_0": accessor(np.where(weight > 0, joints, 0)[used].astype("u1"), 5121, "VEC4", 34962),
            "WEIGHTS_0": accessor(weight[used].astype("<f4"), 5126, "VEC4", 34962),
        }}

    primitives = [primitive(0, tags != EYE), primitive(1, tags == EYE)]

    nodes = []
    for bone, (parent, _) in BONES.items():
        local = AT[bone] - (AT[parent] if parent else 0)
        nodes.append({"name": f"mixamorig:{bone}", "translation": local.tolist()})
    for i, (bone, (parent, _)) in enumerate(BONES.items()):
        if parent:
            nodes[NAMES.index(parent)].setdefault("children", []).append(i)
    mesh_node = len(nodes)
    nodes.append({"name": name, "mesh": 0, "skin": 0})
    armature = len(nodes)
    nodes.append({"name": "Armature", "children": [NAMES.index("Hips")]})

    inverse = np.tile(np.eye(4, dtype="<f4"), (len(NAMES), 1, 1))
    inverse[:, 3, :3] = -np.array([AT[n] for n in NAMES])  # column major
    ibm = accessor(inverse.reshape(len(NAMES), 16), 5126, "MAT4")

    times = np.linspace(0, CLIP_SECONDS, int(round(CLIP_SECONDS * CLIP_FPS)) + 1).astype("<f4")
    time_accessor = accessor(times.reshape(-1, 1), 5126, "SCALAR", bounds=True)
    frames = [pose(t % CLIP_SECONDS) for t in times.astype(float)]
    samplers, channels = [], []

    def track(node, path_name, values, kind):
        samplers.append({"input": time_accessor, "output": accessor(values.astype("<f4"), 5126, kind)})
        channels.append({"sampler": len(samplers) - 1, "target": {"node": node, "path": path_name}})

    for bone in frames[0]:
        track(NAMES.index(bone), "rotation", np.array([quat(*f[bone]) for f in frames]), "VEC4")
    hips = AT["Hips"] - (0, 0.028, 0)  # knees bent, so the body sits lower
    track(NAMES.index("Hips"), "translation", np.tile(hips, (len(times), 1)), "VEC3")

    png = io.BytesIO()
    Image.fromarray(image).save(png, "PNG")
    picture = view(png.getvalue())
    doc = {
        "asset": {"version": "2.0", "generator": "RadDead tools/build_zombies.py",
                  "extras": {"author": "RadDead", "license": "Own work"}},
        "scene": 0, "scenes": [{"nodes": [armature, mesh_node]}], "nodes": nodes,
        "meshes": [{"name": name, "primitives": primitives}],
        "skins": [{"joints": list(range(len(NAMES))), "inverseBindMatrices": ibm, "skeleton": NAMES.index("Hips")}],
        "animations": [{"name": "shamble", "samplers": samplers, "channels": channels}],
        "images": [{"mimeType": "image/png", "bufferView": picture}],
        "samplers": [{"magFilter": 9729, "minFilter": 9729}],
        "textures": [{"source": 0, "sampler": 0}],
        "materials": [
            {"name": "RD_zombie", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0.0, "roughnessFactor": 0.62}},
            {"name": "RD_zombie_eye", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0.0, "roughnessFactor": 0.2},
             "emissiveFactor": [0.55, 0.42, 0.16]},
        ],
        "bufferViews": views, "accessors": accessors, "buffers": [{"byteLength": 0}],
    }
    while len(blob) % 4:
        blob.append(0)
    doc["buffers"][0]["byteLength"] = len(blob)
    head = json.dumps(doc, separators=(",", ":")).encode()
    head += b" " * (-len(head) % 4)
    path.write_bytes(struct.pack("<4sII", b"glTF", 2, 28 + len(head) + len(blob)) + struct.pack("<I4s", len(head), b"JSON") + head
                     + struct.pack("<I4s", len(blob), b"BIN\0") + bytes(blob))


# --- hit radii ---------------------------------------------------------------------------------

# The parts of `zs_core::hit::Part`, in order, as (from bone, to bone).
PARTS = [("Hips", "Spine"), ("Spine", "Spine2"), ("Spine2", "Neck"), ("Neck", "Head"), ("Head", "HeadTop_End"),
         ("Shoulder", "Arm"), ("Arm", "ForeArm"), ("ForeArm", "Hand"), ("Hand", "HandMiddle1"),
         ("UpLeg", "Leg"), ("Leg", "Foot"), ("Foot", "ToeBase")]


# A thumb on a phone cannot aim at a 3 cm wrist, so the thin parts are padded.
THINNEST = {"Neck": 0.07, "Head": 0.11, "Arm": 0.065, "ForeArm": 0.06, "Hand": 0.07, "Leg": 0.07, "Foot": 0.07}


def hit_radii(pos, joints, weight, tris, tags):
    """For each part, the radius that holds most of the skin round its bone."""
    body = np.unique(tris[tags == FLESH])
    main = joints[body, weight[body].argmax(1)]
    out = []
    for a, b in PARTS:
        sides = ("Left", "Right") if a not in AT else ("",)
        found = []
        for side in sides:
            start, end = side + a, side + b
            owners = [start] + (["Spine1"] if start == "Spine" else []) + (["Jaw"] if start == "Head" else [])
            v = pos[body][np.isin(main, [NAMES.index(n) for n in owners])]
            if not len(v):
                found.append(0.0)  # a crawler's legs
                continue
            ab = AT[end] - AT[start]
            t = np.clip((v - AT[start]) @ ab / (ab @ ab), 0, 1)
            found.append(np.percentile(np.linalg.norm(v - AT[start] - t[:, None] * ab, axis=1), 90))
        out.append(max(float(np.mean(found)), THINNEST.get(a, 0.0)))
    return out


def check(name, pos, tris, joints, weight, image):
    if name in SPECIAL:
        assert len(tris) <= MOST_TRIANGLES, f"{len(tris)} triangles"
    assert np.allclose(weight.sum(1), 1), "weights do not add up"
    assert tris.max() < len(pos) and len(tris) < 16000, f"{len(tris)} triangles"
    assert 1.75 < pos[:, 1].max() < 2.0 and pos[:, 1].min() > -0.03, f"height {pos[:, 1].min()} to {pos[:, 1].max()}"
    assert image.shape == (TEXTURE, TEXTURE, 3)
    for bone in ("Jaw", "LeftHandIndex3", "RightHandPinky3", "RightToeBase", "Head", "LeftForeArm"):
        assert ((joints == NAMES.index(bone)) & (weight > 0.5)).any(), f"nothing follows {bone}"


def main(args):
    only = args[args.index("--only") + 1] if "--only" in args else None
    args = [a for a in args if a not in ("--only", only)]
    out = Path(args[0]) if args else OUT
    out.mkdir(parents=True, exist_ok=True)
    for name in ZOMBIES:
        if only and name != only:
            continue
        AT.update({n: np.array(p, float) for n, (_, p) in BONES.items()} | (GUT_REST if "stump" in ZOMBIES[name][4] else {}))
        pos, nor, uv, tris, tags, joints, weight, image = build(name)
        check(name, pos, tris, joints, weight, image)
        write_glb(out / f"{name}.glb", name, pos, nor, uv, tris, tags, joints, weight, image)
        radii = ", ".join(f"{r:.3f}" for r in hit_radii(pos, joints, weight, tris, tags))
        print(f"{name}: {len(tris)} triangles, {(out / f'{name}.glb').stat().st_size // 1024} KB\n    // {name}\n    [{radii}],", flush=True)
    if not only and not args:
        write_walk(WALK_RS)
    print(f"CYCLE_METRES = {cycle_metres():.2f}")


if __name__ == "__main__":
    main(sys.argv[1:])
