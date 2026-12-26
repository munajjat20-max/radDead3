#!/usr/bin/env python3
"""Builds RadDead's zombies: four walkers, two each of brutes, sprinters, limpers and listeners, the berserker, ten older bodies, the crawler, screamer, bloater and riot zombie, their clip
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
from scipy.interpolate import PchipInterpolator
from scipy.sparse import coo_matrix, diags
from scipy.sparse.csgraph import connected_components
from scipy.sparse.linalg import splu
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


def bake(pos, nor, uv, tris, tags, size, colour):
    """Paints the texture: finds the point on the body under every texel and asks `colour` about it."""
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
    image[pixel] = colour(where, normal, tag)
    filled[pixel] = True
    image, filled = image.reshape(size, size, 3), filled.reshape(size, size)
    near = distance_transform_edt(~filled, return_distances=False, return_indices=True)
    return image[near[0], near[1]]


def build(name):
    if name in PEOPLE:
        return build_person(name)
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
    return finish(pos, tris, tags, joints, weight, scale,
                  lambda p, n, tag: paint(p, tag, spec, seed, wounds, occlusion_at(p, n, groups)))


def finish(pos, tris, tags, joints, weight, scale, colour):
    """Unfolds the whole body into one picture and paints it."""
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
    image = bake(pos, nor, uv, tris, tags, TEXTURE, colour)
    return pos, nor, uv, tris, tags, joints, weight, image


# --- people: bodies made of flesh and clothes ----------------------------------------------------
#
# The walkers, brutes, sprinters, limpers and listeners. Flesh and each garment are fields of their own ("layers"), so a hem, a
# cuff or a tear is a real step in the surface, and the painter asks the same layers what it is
# painting. Bones named "Trunk" are picked by height.

HEAD_AT = np.array((0, 1.600, 0.0))
SKIN_TAG, LAYER_TAG, DRAPE_TAG, SHOE_TAG, LOCKS_TAG, TEETH_TAG, BALL_TAG, SOCKET_TAG, WRAP_TAG = range(20, 29)


class Loft:
    """A trunk or garment: ellipses (y, half width, half depth, z) stacked up, flat at both ends.
    `ragged` lets the lower end wander, in metres."""

    def __init__(self, rings, bone="Trunk", ragged=0.0):
        self.bone, self.rings, self.ragged = bone, np.array(sorted(map(tuple, rings)), float), ragged
        y, wide, deep, z = self.rings.T
        self.at = PchipInterpolator(y, self.rings[:, 1:], extrapolate=True)
        self.lo = np.array((-wide.max(), y[0] - ragged, (z - deep).min()))
        self.hi = np.array((wide.max(), y[-1], (z + deep).max()))

    def sdf(self, p):
        y = np.clip(p[..., 1], self.rings[0, 0], self.rings[-1, 0])
        ring = self.at(y)
        q = np.stack([p[..., 0], p[..., 2] - ring[..., 2]], -1)
        r = np.maximum(ring[..., :2], 0.004)
        a = np.linalg.norm(q / r, axis=-1)
        d = np.where(a < 1e-4, -r.min(-1), a * (a - 1) / np.maximum(np.linalg.norm(q / r**2, axis=-1), 1e-6))
        low = self.rings[0, 0] - self.ragged * noise(p * (1, 0.2, 1), 26, 3) if self.ragged else self.rings[0, 0]
        return np.maximum(d, np.maximum(low - p[..., 1], p[..., 1] - self.rings[-1, 0]))


class Sleeve(Cone):
    """A cone cut flat at its far end: a cuff."""

    def __init__(self, bone, a, b, ra, rb=None, ragged=0.0):
        super().__init__(bone, a, b, ra, rb)
        self.ragged = ragged

    def sdf(self, p):
        way = self.b - self.a
        long = np.linalg.norm(way)
        end = (p - self.a) @ (way / long) - long
        if self.ragged:
            end = end + self.ragged * noise(p * (1, 0.2, 1), 30, 5)
        return np.maximum(super().sdf(p), end)


class Between:
    """Another shape, kept between two heights."""

    def __init__(self, shape, low=-9.0, high=9.0):
        self.shape, self.bone, self.low, self.high = shape, shape.bone, low, high
        self.lo, self.hi = shape.lo.copy(), shape.hi.copy()
        self.lo[1], self.hi[1] = max(self.lo[1], low), min(self.hi[1], high)

    def sdf(self, p):
        return np.maximum(self.shape.sdf(p), np.maximum(self.low - p[..., 1], p[..., 1] - self.high))


class Opening:
    """The front of an open garment, cut away: half as wide as `low` at height `y0`, `high` at `y1`."""

    bone = "Trunk"

    def __init__(self, y0, low, y1, high, z=0.0, x=0.0):
        self.y0, self.low, self.y1, self.high, self.z, self.x = y0, low, y1, high, z, x
        w = max(low, high)
        self.lo, self.hi = np.array((x - w, y0 - 0.1, z)), np.array((x + w, y1 + 0.1, 0.4))

    def sdf(self, p):
        t = np.clip((p[..., 1] - self.y0) / (self.y1 - self.y0), 0, 1)
        return np.maximum(np.abs(p[..., 0] - self.x) - (self.low + (self.high - self.low) * t), self.z - p[..., 2])


class Layer:
    """One material of a body. `wrinkle` is how deep its folds are, `look` how it is painted."""

    def __init__(self, look, adds, cuts=(), k=0.018, wrinkle=0.0):
        self.look, self.adds, self.cuts, self.k, self.wrinkle = look, list(adds), list(cuts), k, wrinkle

    def sdf(self, p):
        """Meant for a flat list of points."""
        x, y = np.abs(p[:, 0]), p[:, 1]
        # Arms and legs melt into the trunk at the joint only, never further down: a web of skin
        # there would be torn when the limb lifts.
        apart = np.clip((y - 1.350) / 0.05, 0.12, 1)
        apart = np.where((x > 0.10) & (x < 0.215) & (y > 1.02) & (y < 1.40), apart, 1.0)
        apart = np.where((x < 0.05) & (y < 0.88), 0.2, apart)
        d = np.full(len(p), 1.0)

        def near(s):
            return np.flatnonzero(np.all((p > s.lo - self.k - 0.03) & (p < s.hi + self.k + 0.03), 1))

        for s in self.adds:
            at = near(s)
            d[at] = smooth_min(d[at], s.sdf(p[at]), self.k * apart[at])
        for s in self.cuts:
            at = near(s)
            d[at] = -smooth_min(-d[at], s.sdf(p[at]), 0.004)
        if self.wrinkle:
            at = np.flatnonzero(np.abs(d) < 0.03)
            d[at] += self.wrinkle * folds(p[at])
        return d


def folds(p):
    """Cloth hanging and bunching: -1 to 1."""
    x, y, z = p.T
    drape = noise(p * (1, 0.30, 1), 19, 40) - 0.5
    slack = np.sin(y * 105 + 5 * noise(p, 11, 41) + 26 * np.abs(x) * np.sign(z))
    # Bunched at elbow, knee and ankle.
    arm = np.exp(-(((y - 1.17) / 0.07) ** 2)) * (np.abs(x) > 0.20)
    leg = (np.exp(-(((y - 0.50) / 0.08) ** 2)) + np.exp(-(((y - 0.13) / 0.07) ** 2)) + 0.7 * np.exp(-(((y - 0.88) / 0.05) ** 2))) * (np.abs(x) < 0.21)
    waist = 0.5 * np.exp(-(((y - 1.10) / 0.07) ** 2)) * (np.abs(x) < 0.2)
    return np.clip(1.7 * drape + 0.55 * slack * np.clip(arm + leg + waist, 0, 1), -1, 1)


class Slit:
    """A thin slot cut through every layer, `at` the zombie's left at shoulder height and further out
    below by `slope`. It parts an arm from the ribs and the legs from each other: were they one
    piece there, lifting the limb would tear it. `turn` sets it aslant from front to back, so no
    light falls through between heavy thighs."""

    def __init__(self, s, at, slope, low, high, turn=0.0):
        self.s, self.at, self.slope, self.low, self.high, self.turn = s, at, slope, low, high, turn

    def beyond(self, p):
        """How far past the slot's middle a point lies, away from the body."""
        return p[:, 0] * self.s - self.at - p[:, 2] * self.turn - (AT["LeftArm"][1] - p[:, 1]) * self.slope

    def sdf(self, p):
        return np.maximum(np.abs(self.beyond(p)) - 0.007, np.maximum(self.low - p[:, 1], p[:, 1] - self.high))


def slits(arms, turn=0.0):
    """The two beside the ribs, then the one between the legs. `arms` is (sleeve radius, how far the
    arm stands off) of the left and right arm."""
    arm, elbow = AT["LeftArm"], AT["LeftForeArm"]
    slope = (elbow[0] - arm[0]) / (arm[1] - elbow[1])
    return [Slit(s, arm[0] + out * 0.75 - r - 0.004, slope, 0.94, 1.365) for s, (r, out) in zip((1, -1), arms)] + [Slit(1, 0.0, 0.0, 0.10, 0.815, turn)]


class Wounds:
    """Cuts through every layer, and what shows inside (`inside` layers are not cut)."""

    def __init__(self, cuts=(), inside=()):
        self.cuts, self.inside, self.gaps = list(cuts), list(inside), []


def body_sdf(p, layers, wounds):
    d = np.min([l.sdf(p) for l in layers], 0)
    for w in wounds.gaps + wounds.cuts:
        d = -smooth_min(-d, w.sdf(p), 0.006)
    for l in wounds.inside:
        d = smooth_min(d, l.sdf(p), 0.004)
    return d


def mesh_of(sdf, lo, hi, triangles, voxel, exact=False):
    """`surface`, for a field given as a function."""
    axes = [np.arange(lo[i] - 0.03, hi[i] + 0.03 + voxel, voxel) for i in range(3)]
    shape = [len(a) for a in axes]
    p = np.stack(np.meshgrid(*axes, indexing="ij"), -1).reshape(-1, 3)
    d = np.concatenate([sdf(part) for part in np.array_split(p, len(p) // 400000 + 1)]).reshape(shape)
    v, f, _, _ = marching_cubes(d, 0.0, spacing=(voxel,) * 3)
    v, f = (v + [a[0] for a in axes]).astype(np.float32), f.astype(np.int32)
    # Crumbs of cloth smaller than a coin are no use to anyone.
    _, piece = connected_components(coo_matrix((np.ones(len(f) * 2), (f[:, :2].ravel(), f[:, 1:].ravel())), (len(v),) * 2), directed=False)
    size = np.bincount(piece[f[:, 0]])
    f = f[size[piece[f[:, 0]]] > 0.02 * len(f)]
    used, f = np.unique(f, return_inverse=True)
    v, f = v[used], f.reshape(-1, 3).astype(np.int32)
    for _ in range(3 if exact else 1):  # one go stops early on thin parts, which is as well for toes
        if len(f) > triangles:
            v, f = fast_simplification.simplify(v, f, 1 - triangles / len(f), agg=3)
    v, f = v.astype(float), f.astype(int)
    if np.einsum("ij,ij->i", v[f[:, 0]], np.cross(v[f[:, 1]], v[f[:, 2]])).sum() < 0:
        f = f[:, ::-1]
    return v, f


def box_of(shapes):
    return np.min([s.lo for s in shapes], 0), np.max([s.hi for s in shapes], 0)


class Strap:
    """A flat band over one shoulder, `thick` off the skin that `shapes` make when melted by `k`."""

    bone = "Spine2"

    def __init__(self, shapes, k, x0, x1, low, thick):
        self.skin, self.x0, self.x1, self.low, self.thick = Layer("skin", shapes, k=k), x0, x1, low, thick
        self.lo, self.hi = np.array((x0, low, -0.30)), np.array((x1, 1.70, 0.30))

    def sdf(self, p):
        band = np.maximum(self.x0 - p[:, 0], p[:, 0] - self.x1)
        return np.maximum(self.skin.sdf(p) - self.thick, np.maximum(band, self.low - p[:, 1]))


class Shell:
    """A piece of cloth `thick` over what `shapes` make when melted by `k`, inside the box `lo` to `hi`."""

    def __init__(self, bone, shapes, k, thick, lo, hi, tilt=0.0):
        self.bone, self.skin, self.thick, self.tilt = bone, Layer("skin", shapes, k=k), thick, tilt
        self.lo, self.hi = np.array(lo, float), np.array(hi, float)

    def sdf(self, p):
        q = p + np.outer(p[:, 0] * self.tilt, (0, 1, 0))
        return np.maximum(self.skin.sdf(p) - self.thick, np.maximum(self.lo - q, q - self.hi).max(1))


class Turned:
    """Another shape turned about `pivot`, `degrees` round `axis` (0 x, 1 y, 2 z)."""

    def __init__(self, shape, pivot, degrees, axis=1):
        self.shape, self.bone, self.pivot = shape, shape.bone, np.array(pivot, float)
        a, (i, j) = np.radians(degrees), ((1, 2), (2, 0), (0, 1))[axis]
        self.turn = np.eye(3)
        self.turn[[i, j, i, j], [i, j, j, i]] = np.cos(a), np.cos(a), -np.sin(a), np.sin(a)
        corners = np.array([[(shape.lo, shape.hi)[n >> k & 1][k] for k in range(3)] for n in range(8)])
        corners = (corners - self.pivot) @ self.turn.T + self.pivot
        self.lo, self.hi = corners.min(0), corners.max(0)

    def sdf(self, p):
        return self.shape.sdf((p - self.pivot) @ self.turn + self.pivot)


class Leaning:
    """A trunk or garment pushed out over one hip: `out` metres to the zombie's left at the hips,
    nothing at the ribs, and its belt and hem slanting by `slant`."""

    def __init__(self, shape, out, slant):
        self.shape, self.bone, self.out, self.slant = shape, shape.bone, out, slant
        reach = np.array((abs(out), abs(slant) * 0.2, 0))
        self.lo, self.hi = shape.lo - reach, shape.hi + reach

    def sdf(self, p):
        low = np.clip((1.28 - p[..., 1]) / 0.24, 0, 1)
        low = low * low * (3 - 2 * low)
        q = p.copy()
        q[..., 0] -= self.out * low
        q[..., 1] -= self.slant * p[..., 0] * low
        return self.shape.sdf(q)


def drape(rings, around, rng, ragged=0.03, gap=0.0, tears=(), thick=0.012, flutes=0.10, behind=False, legs=None, shins=0.0, between=0.32, spread=0.0, seat=0.16):
    """A skirt or the tails of a coat: one closed thick sheet round both legs, from the first ring
    (y, half width, half depth, z) to the last. `gap` is the opening at the front (or `behind`), in
    radians each way; `legs` is how the cloth follows them, see over_legs; `tears` are (angle, height,
    half width) notches in the hem. `shins` is how much of a hem at the ankles goes with them and not
    with the thighs, `between` and `seat` how much cloth lies between the legs and between hips and
    thighs, `spread` how much wider per metre down."""
    rings = np.array(rings, float)
    closed = gap == 0
    angles = np.linspace(gap, 2 * np.pi - gap, around, endpoint=not closed) + np.pi * behind
    deep = np.linspace(0, 1, len(rings))
    hem = rng.uniform(-ragged, ragged, around)
    for at, height, half in tears:
        hem += height * np.clip(1 - np.abs(np.angle(np.exp(1j * (angles - at)))) / half, 0, 1)
    wave = np.sin(angles * 7 + rng.uniform(0, 6)) + 0.6 * np.sin(angles * 4 + rng.uniform(0, 6))
    layers = []
    for inset in (0.0, thick):
        rows = []
        for t, (y, wide, back, z) in zip(deep, rings):
            out = 1 + flutes * t * wave
            rows.append(np.stack([np.sin(angles) * (wide * out - inset), y + hem * t**2, z + np.cos(angles) * (back * out - inset)], 1))
        layers.append(np.array(rows))
    v = np.concatenate([l.reshape(-1, 3) for l in layers])
    rows, n = len(rings), len(rings) * around
    f = []
    steps = around if closed else around - 1

    def quad(a, b, c, d):
        f.extend([(a, b, c), (a, c, d)])

    for j in range(rows - 1):
        for i in range(steps):
            a, b = j * around + i, j * around + (i + 1) % around
            quad(a, a + around, b + around, b)
            quad(n + a, n + b, n + b + around, n + a + around)
        if not closed:
            for i, flip in ((0, False), (around - 1, True)):
                a = j * around + i
                edge = (a, n + a, n + a + around, a + around)
                quad(*(edge[::-1] if flip else edge))
    for i in range(steps):
        a, b = i, (i + 1) % around
        quad(a, b, n + b, n + a)
        a, b = a + (rows - 1) * around, b + (rows - 1) * around
        quad(a, n + a, n + b, b)
    f = np.array(f)
    joints, weight = np.zeros((len(v), 4), int), np.zeros((len(v), 4))
    joints[:, :3] = [NAMES.index(b) for b in ("Hips", "LeftUpLeg", "RightUpLeg")]
    if legs is not None:
        weight[:, :3] = over_legs(v, *legs)
    else:
        weight[:, :3] = over_legs(v, between + spread * np.clip(0.95 - v[:, 1], 0, 1), 1.02, seat)
    if shins:
        low = v[:, 1] < 0.62  # nothing there follows the hips any more
        share = shins * np.clip((0.62 - v[low, 1]) / 0.18, 0, 1)
        joints[low, 0], joints[low, 3] = NAMES.index("LeftLeg"), NAMES.index("RightLeg")
        weight[low, 0], weight[low, 3] = weight[low, 1] * share, weight[low, 2] * share
        weight[low, 1:3] *= (1 - share)[:, None]
    return v, f, joints, weight


def over_legs(v, wide, top, deep):
    """How much cloth round both legs follows the hips, the left and the right thigh: shared evenly
    across `wide` metres, and from the hips at height `top` to the legs `deep` below it."""
    left = np.clip(0.5 + v[:, 0] / wide, 0, 1)
    legs = np.clip((top - v[:, 1]) / deep, 0, 1)
    return np.stack([1 - legs, legs * left, legs * (1 - left)], 1)


def even_weights(v, f, shapes, reach=1.0, gaps=(), legs=True):
    """Every vertex first follows the bone it lies on alone; that is then spread along the surface,
    never through the air: by about 2 cm at an elbow and 5 cm at the armpit and hip."""
    used = sorted({s.bone for s in shapes}, key=str)
    d = np.stack([np.min([s.sdf(v) for s in shapes if s.bone == b], 0) for b in used], 1)
    for i, slit in enumerate(gaps):  # what lay over the other side before the slot was cut
        side, beside = "Left" if slit.s > 0 else "Right", (v[:, 1] < slit.high) & (v[:, 1] > slit.low)
        if i < 2:
            out = np.array([b in (side + "Arm", side + "ForeArm") for b in used])
            back = ~out
        else:
            out, back = (np.array([b in (s + "UpLeg", s + "Leg") for b in used]) for s in ("Left", "Right"))
        d[np.ix_(beside & (slit.beyond(v) < 0), out)] = 9
        d[np.ix_(beside & (slit.beyond(v) > 0), back)] = 9
    nearest = d.argmin(1)
    trunk = np.array(("Hips", "Spine", "Spine1", "Spine2", "Neck"))[np.searchsorted((1.055, 1.18, 1.30, 1.505), v[:, 1])]
    owner = [NAMES.index(trunk[i] if used[n] == "Trunk" else used[n]) for i, n in enumerate(nearest)]
    first = np.zeros((len(v), len(NAMES)))
    first[np.arange(len(v)), owner] = 1
    # Whatever hangs below the hips goes with the legs it hangs over, and so does the seat. From
    # there down the inside of a heavy thigh lets go of the other leg little by little.
    if "Trunk" in used and legs:
        # Measured from the slot between the legs, so both ends of a slanting one move as one.
        turn = gaps[2].turn if len(gaps) > 2 else 0
        across, low = v - np.outer(np.clip(v[:, 2], -0.1, 0.1) * turn, (1, 0, 0)), 0.55 if turn else 0.814
        seat = np.isin(nearest, [used.index(b) for b in ("LeftUpLeg", "RightUpLeg") if b in used]) & (v[:, 1] > low)
        hangs = np.flatnonzero(((nearest == used.index("Trunk")) | seat) & (v[:, 1] < 1.05))
        share = np.zeros((len(hangs), len(NAMES)))
        share[:, [NAMES.index(b) for b in ("Hips", "LeftUpLeg", "RightUpLeg")]] = over_legs(across[hangs], 0.24, 1.05, 0.22)
        own = np.where(seat[hangs], np.clip((0.815 - v[hangs, 1]) / (0.815 - low), 0, 1), 0)[:, None]
        first[hangs] = first[hangs] * own + share * (1 - own)
    # Over the top of a shoulder the arm takes over little by little, by place alone: folds of cloth
    # that lie on each other then move as one and never turn inside out.
    for side, s in (("Left", 1), ("Right", -1)):
        if side + "Arm" in used:
            arm, joint = NAMES.index(side + "Arm"), AT[side + "Arm"]
            out = np.clip((v[:, 0] * s - joint[0] * s) / (0.12 * reach**0.5) + 0.6, 0, 1)
            out = out * out * (3 - 2 * out)
            top = np.clip((v[:, 1] - joint[1] + 0.07) / 0.06, 0, 1) * (v[:, 0] * s > 0.04) * (v[:, 1] < joint[1] + 0.12)
            rest = np.where((np.array(owner) == arm)[:, None], np.eye(len(NAMES))[NAMES.index(side + "Shoulder")], first)
            rest[:, arm] = 0
            place = rest * (1 - out)[:, None]
            place[:, arm] = out
            first = first * (1 - top)[:, None] + place * top[:, None]

    def by(joint):
        return np.min([np.linalg.norm(v - AT[side + joint], axis=1) for side in ("Left", "Right")], 0)

    soft = np.full(len(v), 0.020)
    soft = np.where(np.abs(v[:, 0]) < 0.19, np.where(v[:, 1] > 1.02, 0.036, soft), soft)
    soft = np.maximum(soft, 0.074 * np.clip(2 - by("Arm") / 0.11, 0, 1))
    soft = np.maximum(soft, 0.058 * np.clip(2 - by("UpLeg") / 0.13, 0, 1))
    soft = np.where(by("HandMiddle1") < 0.13, 0.008, soft)
    soft = np.where(v[:, 1] > 1.53, 0.012, soft) * reach
    a, b = np.unique(np.sort(np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]]), 1), axis=0).T
    pull = (np.minimum(soft[a], soft[b]) / np.maximum(np.linalg.norm(v[a] - v[b], axis=1), 0.003)) ** 2
    links = coo_matrix((np.concatenate([pull, pull]), (np.concatenate([a, b]), np.concatenate([b, a]))), (len(v),) * 2).tocsr()
    system = diags(1 + np.asarray(links.sum(1)).ravel()) - links
    full = np.clip(splu(system.tocsc()).solve(first), 0, 1)
    joints = np.argsort(full, 1)[:, ::-1][:, :4]
    top = np.take_along_axis(full, joints, 1)
    top[top < 0.01] = 0
    return joints, top / top.sum(1, keepdims=True)


# --- people: flesh --------------------------------------------------------------------------------


def both(make):
    return [shape for side, s in (("Left", 1), ("Right", -1)) for shape in make(side, s)]


def grown(rings, by, low=None, high=None, **more):
    """A garment over a trunk: its rings `by` thicker, cut to a height."""
    rings = np.array(sorted(rings), float)
    at = PchipInterpolator(rings[:, 0], rings[:, 1:])
    low, high = rings[0, 0] if low is None else low, rings[-1, 0] if high is None else high
    ys = np.linspace(low, high, 9)
    by = np.interp(ys, *np.array(sorted(by)).T) if isinstance(by, (list, tuple)) else by
    out = at(np.clip(ys, rings[0, 0], rings[-1, 0]))
    return Loft(np.column_stack([ys, out[:, 0] + by, out[:, 1] + by, out[:, 2]]), **more)


def arm_flesh(side, s, r, out=0.0, drop=0.0):
    """Shoulder to wrist. `r` is (shoulder, upper arm, elbow, forearm, wrist), `out` pushes the
    flesh away from the body, `drop` lowers the shoulder."""
    push = np.array((s * out, 0, 0))
    arm, elbow, hand = AT[side + "Arm"] + (0, -drop, 0), AT[side + "ForeArm"], AT[side + "Hand"]
    mid = arm + (elbow - arm) * 0.45 + push + (0, 0, 0.004)
    fore = elbow + (hand - elbow) * 0.28 + push * 0.8
    return [
        Ball(side + "Arm", arm + push * 0.5 + (s * 0.004, -0.022, 0), (r[0], r[0] * 1.15, r[0] * 1.05)),
        Cone(side + "Arm", arm + push * 0.5 + (0, -0.02, 0), mid, r[0] * 0.9, r[1]),
        Cone(side + "Arm", mid, elbow + push * 0.5, r[1], r[2]),
        Cone(side + "ForeArm", elbow + push * 0.5, fore, r[2], r[3]),
        Cone(side + "ForeArm", fore, fore + (hand - fore) * 0.65, r[3], r[4] * 1.18),
        Cone(side + "ForeArm", fore + (hand - fore) * 0.65, hand, r[4] * 1.18, r[4]),
    ]


def leg_flesh(side, s, r):
    """Hip to ankle. `r` is (thigh, knee, calf, ankle)."""
    hip, knee, foot = AT[side + "UpLeg"], AT[side + "Leg"], AT[side + "Foot"]
    calf = knee + (foot - knee) * 0.33 + (0, 0, -0.012)
    return [
        Cone(side + "UpLeg", hip + (0, -0.03, -0.004), knee + (0, 0.02, 0), r[0], r[1]),
        Ball(side + "Leg", knee + (0, 0, 0.012), r[1] * 1.03),
        Cone(side + "Leg", knee, calf, r[1], r[2]),
        Cone(side + "Leg", calf, foot + (0, 0.01, 0), r[2], r[3]),
    ]


# How far a walker's other shoulder is drawn up, in metres.
HUNCH = 0.020


def shoulders(rise, r, low_side, drop):
    """The slope from neck to arm. The low side hangs `drop` lower, and the other is hunched up."""
    return both(lambda side, s: [
        Cone(side + "Shoulder", (s * 0.045, 1.490 + rise, -0.022), (s * 0.165, 1.447 - (drop if s == low_side else -HUNCH), -0.014), r, r * 0.95)])


def trouser_leg(side, s, r, end=0.075, ragged=0.0):
    """`r` is (thigh, knee, hem); `end` is the height of the hem."""
    hip, knee, foot = AT[side + "UpLeg"], AT[side + "Leg"], AT[side + "Foot"]
    out = [Cone(side + "UpLeg", hip + (0, -0.03, -0.004), knee + (0, 0.01, 0.006), r[0], r[1])]
    if end < 0.5:
        t = (knee[1] - end) / (knee[1] - foot[1])
        calf = knee + (foot - knee) * 0.33 + (0, 0, -0.008)
        if t < 0.4:
            return out + [Sleeve(side + "Leg", knee + (0, 0.01, 0.006), knee + (foot - knee) * t + (0, 0, -0.008), r[1], r[2], ragged)]
        return out + [Cone(side + "Leg", knee + (0, 0.01, 0.006), calf, r[1], (r[1] + r[2]) / 2), Sleeve(side + "Leg", calf, knee + (foot - knee) * t, (r[1] + r[2]) / 2, r[2], ragged)]
    t = (hip[1] - end) / (hip[1] - knee[1])
    return [Sleeve(side + "UpLeg", hip + (0, -0.03, -0.004), hip + (knee - hip) * t, r[0], r[2], ragged)]


def sleeve(side, s, r, end=1.0, out=0.0, drop=0.0, ragged=0.0):
    """`r` is (shoulder, upper arm, elbow, cuff). `end` 0 to 1 is down the upper arm, 1 to 2 down the forearm."""
    push = np.array((s * out, 0, 0))
    arm, elbow, hand = AT[side + "Arm"] + (0, -drop, 0), AT[side + "ForeArm"], AT[side + "Hand"]
    top = Ball(side + "Arm", arm + push * 0.5 + (s * 0.003, -0.020, 0), (r[0], r[0] * 1.12, r[0] * 1.04))
    start = arm + push * 0.5 + (0, -0.02, 0)
    if end <= 1:
        return [top, Sleeve(side + "Arm", start, start + (elbow + push - start) * end, r[0] * 0.92, r[3], ragged)]
    mid = arm + (elbow - arm) * 0.5 + push
    return [top, Cone(side + "Arm", start, mid, r[0] * 0.92, r[1]), Cone(side + "Arm", mid, elbow + push * 0.5, r[1], r[2]),
            Sleeve(side + "ForeArm", elbow + push * 0.5, elbow + (hand - elbow) * (end - 1), r[2], r[3], ragged)]


def shirt_collar(neck, r=0.0125, open_to=1.425, high=1.516):
    """Turned down round a neck of radius `neck`, its points at the front."""
    out, back = neck + 0.010, -0.016
    ring = lambda a, lower=0.0, more=0.0: np.array((np.sin(a) * (out + more), high - lower, back - np.cos(a) * (out + more)))
    return both(lambda side, s: [
        Cone("Spine2", ring(0), ring(s * 0.8, 0.003), r), Cone("Spine2", ring(s * 0.8, 0.003), ring(s * 1.6, 0.016), r),
        Cone("Spine2", ring(0, 0.022, 0.010), ring(s * 0.8, 0.025, 0.010), r), Cone("Spine2", ring(s * 0.8, 0.025, 0.010), ring(s * 1.6, 0.038, 0.010), r),
        Cone("Spine2", ring(s * 1.6, 0.016), (s * 0.022, open_to + 0.022, 0.084), r),
        Cone("Spine2", ring(s * 1.6, 0.038, 0.010), (s * 0.052, open_to - 0.016, 0.100), r, r * 0.6),
        Cone("Spine2", (s * 0.022, open_to + 0.022, 0.084), (s * 0.052, open_to - 0.016, 0.100), r, r * 0.6)])


def fingers(side, s, thick, claw, wrist):
    """A hand on its own, meshed finer than the body so the fingers stay apart. It begins
    in a ball round the wrist joint, wider than the forearm's end: a wrist that turns shows no stump,
    and the two cross steeply enough for a clean seam."""
    at = lambda n: AT[side + n]
    palm = at("Hand") + (s * 0.006, -0.036, -0.003)
    adds = [Cone(side + "Hand", at("Hand"), palm + (0, 0.004, 0), wrist * 1.12 + 0.0008, 0.0175 * thick),
            Ball(side + "Hand", palm, (0.0155 * thick, 0.050, 0.038 * thick**0.7)),
            Cone(side + "Hand", at("Hand") + (0, -0.012, 0.012), at("HandThumb1") + (0, -0.012, 0.004), 0.015 * thick, 0.0115 * thick)]
    for finger in ("Index", "Middle", "Ring", "Pinky", "Thumb"):
        joints = [at(f"Hand{finger}{i}") for i in (1, 2, 3)]
        reach = 0.85 if finger != "Pinky" else 0.7
        tip = joints[2] + (joints[2] - joints[1]) * reach
        size = min(thick, 1.5) * {"Pinky": 0.85, "Thumb": 1.15}.get(finger, 1.0)
        if finger != "Thumb":
            adds.append(Cone(side + "Hand", at("Hand") + (joints[0] - at("Hand")) * 0.5, joints[0], 0.0105 * size, 0.0098 * size))
        for i, (a, b, ra, rb) in enumerate(zip(joints, joints[1:] + [tip], (0.0098, 0.0086, 0.0078), (0.0086, 0.0078, 0.0062))):
            adds.append(Cone(f"{side}Hand{finger}{i + 1}", a, b, ra * size, rb * size))
        way = (tip - joints[2]) / np.linalg.norm(tip - joints[2])
        adds.append(Cone(f"{side}Hand{finger}3", tip, tip + way * claw + (-s * claw * 0.25, 0, claw * 0.2), 0.0060 * size, 0.0036))
    return adds


def bare_foot(side, s, size=1.0):
    """A foot on its own: it begins just over its joint, cut flat, and the heel hangs from that."""
    ankle, ball = AT[side + "Foot"], AT[side + "ToeBase"]
    adds = [Cone(side + "Foot", ankle + (0, 0.004, 0), ankle + (0, -0.052, -0.016), 0.0325 * size, 0.034 * size),
            Cone(side + "Foot", ankle + (0, -0.008, 0.004), ball + (0, 0.002, -0.012), 0.034 * size, 0.026 * size),
            Cone(side + "Foot", ankle + (0, -0.050, -0.010), ball + (s * 0.004, -0.010, -0.020), 0.030 * size, 0.024 * size),
            Cone(side + "Foot", ball + (s * 0.016, -0.008, -0.055), ball + (s * 0.020, -0.012, 0.0), 0.020 * size),
            Cone(side + "Foot", ball + (-s * 0.018, -0.004, -0.02), ball + (-s * 0.018, -0.010, 0.012), 0.022 * size)]
    for i, (x, z, r) in enumerate(((-0.024, 0.080, 0.0125), (-0.004, 0.078, 0.0085), (0.012, 0.068, 0.0082), (0.026, 0.055, 0.0078), (0.039, 0.040, 0.0078))):
        root = ball + (s * x * 0.85 * size, -0.012, 0.008)
        adds.append(Cone(side + "ToeBase", root, ball + (s * x * size, -0.020, z), r * size, r * 0.9 * size))
    return [Between(a, low=0.002, high=ankle[1] + 0.016) for a in adds]


def shoe(side, s, size=1.0, shaft=0.15):
    """A worn work boot with a thick sole: (upper, sole, shaft). `shaft` is how high it goes; one over
    the ankle is a piece of its own that stays with the shin, so a lost foot comes off clean."""
    ankle, ball, toe = AT[side + "Foot"], AT[side + "ToeBase"], AT[side + "Toe_End"]
    heel = ankle + (0, -0.045, -0.018)
    assert shaft >= ankle[1] + 0.005, "the shin would stand on top of the shoe"
    high = shaft > 0.12
    collar = [Between(Cone(side + ("Leg" if high else "Foot"), ankle + (0, 0.13, 0.0), ankle, 0.045 * size, 0.0415 * size), high=shaft)]
    upper = [Cone(side + "Foot", heel, ball + (0, 0.012, -0.01), 0.041 * size, 0.043 * size),
             Cone(side + "Foot", ankle + (0, -0.008, 0.0), ball + (0, 0.020, -0.02), 0.048 * size, 0.034 * size),
             Cone(side + "ToeBase", ball + (0, 0.010, 0.0), toe + (-s * 0.002, 0.008, -0.022), 0.043 * size, 0.036 * size)] + ([] if high else collar)
    sole = [Cone(side + "Foot", heel + (0, -0.035, 0), ball + (0, -0.02, 0), 0.049 * size, 0.052 * size),
            Cone(side + "ToeBase", ball + (0, -0.02, 0), toe + (-s * 0.002, -0.015, -0.018), 0.052 * size, 0.044 * size)]
    return [Between(a, low=0.004, high=ankle[1] + 0.010 if high else shaft) for a in upper], [Between(a, low=0.0, high=0.030) for a in sole], collar if high else []


# What makes a face. Lengths in metres at the size of the head before `size`.
FACE = {"wide": 1.0, "long": 0.0, "brow": 0.013, "cheek": 0.017, "hollow": 0.8, "nose": 1.0, "nose_x": 0.0, "jaw": 1.0, "chin": 0.017,
        "open": 5.0, "mouth": 0.026, "ears": 1.0, "size": 1.0, "neck": 0.050, "wounds": (), "eyes": (1, -1), "at": (0, 0, 0), "drop": 0.0, "push": 0.0}  # `drop` and `push`: how much lower and further out the jaw hangs, torn loose


def face_place(face):
    """Where a point of the plain head goes on this one."""
    return lambda p: HEAD_AT + face["at"] + (np.asarray(p, float) - HEAD_AT) * face["size"]


def swing_jaw(p, degrees):
    hinge, a = np.array((0, 1.650, 0.008)), np.radians(degrees)
    x, y, z = np.asarray(p, float) - hinge
    return hinge + (x, y * np.cos(a) - z * np.sin(a), y * np.sin(a) + z * np.cos(a))


def face_shapes(face):
    """(adds, cuts, wounds) of a head in one piece: skull, nose, lips, jaw, ears and neck."""
    w, down, jaw = face["wide"], -face["long"], face["jaw"]
    move = lambda p, drop=face["drop"]: swing_jaw(np.array(p, float) + (0, down * 0.6 - drop, face["push"] if drop else 0), face["open"])
    adds = [
        Ball("Head", (0, 1.714, -0.004), (0.073 * w, 0.086, 0.091)),
        Ball("Head", (0, 1.662, 0.034), (0.058 * w, 0.066, 0.056)),
        Cone("Head", (-0.040 * w, 1.703, 0.074), (0.040 * w, 1.703, 0.074), face["brow"]),
        Cone("Head", (0, 1.697, 0.084), (face["nose_x"], 1.662, 0.099), 0.0075, 0.0105 * face["nose"]),
        Ball("Head", (0, 1.634 + down * 0.5, 0.070), (0.031, 0.020, 0.026)),
        Cone("Head", (-face["mouth"] * 0.8, 1.6265 + down * 0.6, 0.086), (face["mouth"] * 0.8, 1.6265 + down * 0.6, 0.086), 0.0072),
        Ball("Jaw", move((0, 1.604, 0.044)), (0.040 * jaw, 0.022, 0.044)),
        Ball("Jaw", move((0, 1.583, 0.076)), face["chin"]),
        Cone("Jaw", move((-face["mouth"] * 0.7, 1.609, 0.084)), move((face["mouth"] * 0.7, 1.609, 0.084)), 0.0078),
        Cone("Neck", (0, 1.462, -0.020), (0, 1.560, -0.010), face["neck"] * 1.04, face["neck"]),
        Cone("Neck", (0, 1.560, -0.010), (0, 1.640, -0.014), face["neck"], face["neck"] * 0.96),
    ]
    cuts = [Ball("Head", (0, 1.6175 + down * 0.6 - face["open"] * 0.0006 - face["drop"] / 2, 0.080),
                 (face["mouth"] * 1.02, 0.0035 + face["open"] * 0.00085 + face["drop"] / 2, 0.030))]
    for s in (1, -1):
        adds += [
            Ball("Head", (s * 0.046 * w, 1.664, 0.064), face["cheek"]),
            Ball("Head", (face["nose_x"] + s * 0.0095, 1.6585, 0.092), 0.0078 * face["nose"]),
            Cone("Jaw", move((s * 0.055 * jaw, 1.645, 0.010), 0.0), move((s * 0.045 * jaw, 1.598, 0.036)), 0.0155),
            Cone("Jaw", move((s * 0.045 * jaw, 1.598, 0.036)), move((s * 0.014, 1.583, 0.076)), 0.0155, 0.0135),
            Ball("Head", (s * 0.074 * w, 1.674, -0.004), (0.009 * face["ears"], 0.025 * face["ears"], 0.015)),
        ]
        cuts += [Ball("Head", (s * 0.031, 1.684, 0.098), (0.0195, 0.0135, 0.027)),
                 Ball("Head", (s * 0.074 * w, 1.632, 0.066), (0.012 + 0.012 * face["hollow"], 0.024, 0.030))]
    place, size = face_place(face), face["size"]
    wounds = [Ball("Head", c, r) for c, r in face["wounds"]]
    adds += face.get("more", ())
    if "big_ears" in face:
        adds = [a for a in adds if not (isinstance(a, Ball) and a.bone == "Head" and abs(a.c[0]) == 0.074 * w)]
    for shape in adds + cuts + wounds:
        if isinstance(shape, Cone):
            shape.__init__(shape.bone, place(shape.a) if shape.bone != "Neck" else shape.a, place(shape.b) if shape.bone != "Neck" else shape.b,
                           shape.ra * (size if shape.bone != "Neck" else 1), shape.rb * (size if shape.bone != "Neck" else 1))
        else:
            shape.__init__(shape.bone, place(shape.c), shape.r * size)
    if "big_ears" in face:
        plates, hollows = big_ears(face)
        adds, cuts = adds + plates, cuts + hollows
        # Their long neck: narrow in the middle, a cord down each side of the throat and the windpipe.
        r = face["neck"]
        adds = [a for a in adds if a.bone != "Neck"] + [Cone("Neck", (0, 1.455, -0.020), (0, 1.555, -0.014), r * 1.12, r * 0.84), Cone("Neck", (0, 1.555, -0.014), (0, 1.660, -0.012), r * 0.84, r * 0.98)]
        adds += [Cone("Neck", (0, 1.475, r - 0.018), (0, 1.610, r * 0.84 - 0.010), 0.0095)]
        adds += [Cone("Neck", (s * r * 1.05, 1.668, 0.004), (s * 0.012, 1.468, r - 0.004), 0.0100, 0.0085) for s in (1, -1)]
    return adds, cuts, wounds


def big_ears(face):
    """(adds, cuts): ears like cupped hands, standing off the head. `big_ears` is their size and how
    far they stand off, in degrees."""
    place, (big, off), adds, cuts = face_place(face), face["big_ears"], [], []
    for s in (1, -1):
        root = place((s * 0.066 * face["wide"], 1.676, 0.004))
        rim = [root + np.array((0, up, -back)) * big for up, back in
               ((0.012, -0.002), (0.034, 0.004), (0.045, 0.018), (0.036, 0.034), (0.012, 0.036), (-0.012, 0.026), (-0.030, 0.012), (-0.034, 0.002), (-0.020, -0.003))]
        ear = [Cone("Head", a, b, 0.0052 * big) for a, b in zip(rim, rim[1:])]
        ear += [Ball("Head", root + np.array((-s * 0.003, 0.006, -0.016)) * big, np.array((0.0052, 0.036, 0.021)) * big)]
        adds += [Turned(a, root, -s * off) for a in ear]
        cuts.append(Turned(Ball("Head", root + np.array((s * 0.008, 0.000, -0.012)) * big, np.array((0.0085, 0.017, 0.011)) * big), root, -s * off))
    return adds, cuts


def face_bits(face, rng):
    """(vertices, triangles, tag, bone): teeth and eyes."""
    place, down, out = face_place(face), -face["long"] * 0.6, []
    big, more = face.get("teeth", (1.0, 0))  # how long and how many more
    for bone, y, way, count in (("Head", 1.6235, -1, 7 + more), ("Jaw", 1.6095, 1, 6 + more)):
        for x in np.linspace(-0.82, 0.82, count) * face["mouth"]:
            if rng.random() < 0.16:
                continue
            z = 0.0835 - 14 * x * x
            path = [(x, y + down - way * 0.004, z - 0.003), (x * 1.02, y + down + way * rng.uniform(0.0055, 0.0085) * big, z)]
            if bone == "Jaw":
                path = [swing_jaw(np.array(p) - (0, face["drop"], -face["push"]), face["open"]) for p in path]
            v, f = tube(path, [0.0044 * big**0.4, 0.0026 / big], 4)
            out.append((place(v), f, TEETH_TAG, bone))
    for s in face["eyes"]:
        eye = np.array((s * 0.031, 1.6845, 0.066))
        out.append((*tube(place([eye, eye + (0, 0, 0.008), eye + (0, -0.0005, 0.0125)]), np.array((0.0145, 0.0125, 0.0055)) * face["size"], 8), BALL_TAG, "Head"))
        out.append((*tube(place([eye + (0, -0.0005, 0.010), eye + (0, -0.0008, 0.0145)]), np.array((0.0066, 0.0046)) * face["size"], 7), EYE, "Head"))
    return out


def locks(cap, clumps, face, clear=0.030):
    """Hair: a cap over the skull and big clumps, (points, thickness), melted into one closed shape."""
    place, size = face_place(face), face["size"]
    w = face["wide"]
    adds = [Ball("Head", place((0, 1.717, -0.009)), np.array((0.073 * w + cap, 0.086 + cap, 0.090 + cap)) * size)]
    for points, thick in clumps:
        points = place(smooth_path(points, 2)) if len(points) > 2 else place(points)
        r = np.interp(np.linspace(0, 1, len(points)), (0, 0.35, 1), (0.8, 1.0, 0.28)) * thick * size
        adds += [Cone("Head", a, b, ra, rb) for a, b, ra, rb in zip(points, points[1:], r, r[1:])]
    # Clear of the face, the ears and the inside of the head.
    cuts = [Ball("Head", place((0, 1.655, 0.100)), np.array((0.062 * w, 0.075 - clear + 0.03, 0.085)) * size)]
    return adds, cuts


# --- people: one by one ------------------------------------------------------------------------------

# Trunks, as (height, half width, half depth, z).
MAN = [(0.880, 0.135, 0.098, -0.012), (0.955, 0.160, 0.112, -0.010), (1.060, 0.148, 0.106, -0.004), (1.160, 0.143, 0.104, -0.004),
       (1.270, 0.154, 0.112, -0.008), (1.360, 0.158, 0.110, -0.012), (1.430, 0.142, 0.088, -0.016), (1.490, 0.080, 0.062, -0.018)]
WOMAN = [(0.880, 0.142, 0.100, -0.014), (0.950, 0.163, 0.112, -0.014), (1.050, 0.136, 0.096, -0.006), (1.140, 0.118, 0.086, -0.004),
         (1.250, 0.130, 0.094, -0.008), (1.340, 0.140, 0.098, -0.012), (1.420, 0.126, 0.078, -0.016), (1.480, 0.070, 0.054, -0.018)]


def chest(size, y=1.318, x=0.060, z=0.072):
    return both(lambda side, s: [Ball("Trunk", (s * x, y, z), (size, size * 0.95, size * 0.85))])


def ribs(side, ys, wide, deep, r=0.0085):
    """Bare ribs across a hole, both ends sunk in the flesh."""
    out = []
    for y in ys:
        path = smooth_path([(side * 0.012, y - 0.016, deep * 0.90), (side * wide * 0.55, y - 0.004, deep), (side * wide, y + 0.008, deep * 0.62)], 2)
        out += [Cone("Trunk", a, b, r) for a, b in zip(path, path[1:])]
    return out


def entrails(centre, radius, count, rng, r=0.015):
    """A tangle of gut that fills a hole and slides out of it."""
    c = np.array(centre, float)
    path = [c + rng.uniform(-1, 1, 3) * radius + (0, -i * 0.012, 0) for i in range(count)]
    path = smooth_path(path, 3)
    return [Cone("Trunk", a, b, r * (0.85 + 0.3 * rng.random())) for a, b in zip(path, path[1:])]


def walker_male_a(rng):
    """A working man of forty: check shirt hanging out, sleeves rolled, loose trousers, boots."""
    low, high = dict(drop=0.034), dict(drop=-HUNCH)
    trunk = [(y, wide + 0.004, deep + 0.006 + 0.016 * np.exp(-((y - 1.08) / 0.09) ** 2), z + 0.010 * np.exp(-((y - 1.08) / 0.09) ** 2)) for y, wide, deep, z in MAN]
    flesh = [Loft(trunk)] + shoulders(0.0, 0.040, 1, 0.034)
    flesh += both(lambda side, s: arm_flesh(side, s, (0.049, 0.043, 0.035, 0.039, 0.0185), **(low if s == 1 else high)) + leg_flesh(side, s, (0.072, 0.047, 0.043, 0.028)))
    trousers = [grown(trunk, 0.006, 0.890, 1.05)] + both(lambda side, s: trouser_leg(side, s, (0.088, 0.066, 0.064 if s == 1 else 0.060), 0.055, 0.02))
    shirt = [grown(trunk, [(0.86, 0.040), (0.95, 0.031), (1.08, 0.019), (1.2, 0.017), (1.5, 0.010)], 0.865, 1.478, ragged=0.045)] + shoulders(0.0, 0.049, 1, 0.034)
    shirt += both(lambda side, s: sleeve(side, s, (0.058, 0.054, 0.051, 0.052), 1.16 if s == 1 else 1.04, ragged=0.02, **(low if s == 1 else high)))
    rolled = both(lambda side, s: [Sleeve(side + "ForeArm" if s == 1 else side + "Arm", *([AT[side + "ForeArm"] + (AT[side + "Hand"] - AT[side + "ForeArm"]) * t for t in ((0.05, 0.17) if s == 1 else (-0.09, 0.03))]), 0.0555)])
    wound = Ball("Trunk", (-0.078, 1.265, 0.100), (0.058, 0.066, 0.060))
    return {
        "arms": ((0.062, 0), (0.055, 0)), "drops": (0.030, 0), "skin": (108, 97, 84), "hair": (38, 31, 25), "hand": (1.08, 0.004, 0.0185), "shoes": (1.02, 1.02), "shaft": 0.16,
        "looks": {"trousers": ((44, 47, 52), "work"), "shirt": ((86, 50, 42), "check"), "collar": ((66, 38, 33), "plain"), "shoe": ((42, 33, 25), "leather")},
        "layers": [Layer("skin", flesh, k=0.022), Layer("trousers", trousers, wrinkle=0.010, k=0.012),
                   Layer("shirt", shirt + rolled, [Ball("Trunk", (-0.055, 0.875, 0.13), (0.055, 0.085, 0.08)), Opening(1.40, 0.004, 1.49, 0.034, 0.03)], wrinkle=0.009),
                   Layer("collar", shirt_collar(0.053)),
                   Layer("skin", [Cone("Neck", (0, 1.44, -0.018), (0, 1.52, -0.016), 0.050)])],
        "wounds": Wounds([wound], [Layer("bone", ribs(-1, (1.295, 1.262, 1.229), 0.118, 0.106), k=0.004)]),
        "face": FACE | {"brow": 0.0155, "nose": 1.2, "nose_x": 0.004, "jaw": 1.10, "chin": 0.019, "open": 6, "hollow": 0.6, "neck": 0.053,
                        "wounds": (((0.050, 1.622, 0.070), (0.021, 0.015, 0.026)),)},
        "locks": locks(0.011, [([(0.04, 1.795, 0.030), (0.055, 1.775, 0.055), (0.052, 1.752, 0.070)], 0.013), ([(-0.03, 1.80, 0.02), (-0.02, 1.79, 0.055), (0.0, 1.772, 0.078)], 0.015),
                               ([(0.0, 1.70, -0.085), (0.01, 1.655, -0.082), (0.0, 1.615, -0.070)], 0.026)], FACE),
    }


def walker_male_b(rng):
    """Thin, long-faced, in an open jacket much too big for him; opened belly, one trouser leg and shoe gone."""
    trunk = [(y, wide - 0.018, deep - 0.012 - 0.012 * np.exp(-((y - 1.12) / 0.07) ** 2), z) for y, wide, deep, z in MAN]
    flesh = [Loft(trunk)] + shoulders(0.0, 0.034, -1, 0.026)
    side_drop = lambda s: 0.026 if s == -1 else -HUNCH
    flesh += both(lambda side, s: arm_flesh(side, s, (0.042, 0.035, 0.030, 0.033, 0.0165), drop=side_drop(s)) + leg_flesh(side, s, (0.066, 0.045, 0.043, 0.026)))
    trousers = [grown(trunk, 0.006, 0.890, 1.045)] + trouser_leg("Left", 1, (0.074, 0.055, 0.050), 0.055, 0.02) + trouser_leg("Right", -1, (0.074, 0.055, 0.062), 0.40, 0.05)
    vest = [grown(trunk, 0.010, 0.985, 1.470, ragged=0.05)] + shoulders(0.0, 0.037, -1, 0.026)
    coat = [grown(trunk, [(0.79, 0.060), (0.95, 0.046), (1.1, 0.045), (1.25, 0.036), (1.36, 0.030), (1.5, 0.018)], 0.790, 1.482, ragged=0.03)] + shoulders(0.004, 0.052, -1, 0.026)
    coat += both(lambda side, s: sleeve(side, s, (0.064, 0.058, 0.055, 0.050), 1.90 if s == 1 else 1.62, drop=side_drop(s), ragged=0.03))
    lapels = both(lambda side, s: [Cone("Trunk", (s * 0.062, 1.490, 0.010), (s * 0.075, 1.400, 0.092), 0.014, 0.017), Cone("Trunk", (s * 0.075, 1.400, 0.092), (s * 0.070, 1.255, 0.105), 0.017, 0.009),
                                   Cone("Spine2", (0, 1.512, -0.068), (s * 0.055, 1.506, -0.040), 0.017), Cone("Spine2", (s * 0.055, 1.506, -0.040), (s * 0.062, 1.490, 0.010), 0.017, 0.015)])
    belly = Ball("Trunk", (0.012, 1.105, 0.085), (0.062, 0.070, 0.062))
    return {
        "arms": ((0.058, 0), (0.065, 0)), "drops": (0, 0.022), "skin": (99, 96, 88), "hair": (58, 52, 44), "hand": (0.98, 0.010, 0.0165), "shoes": (0.98, None), "shaft": 0.10,
        "looks": {"trousers": ((62, 55, 42), "work"), "vest": ((104, 98, 84), "plain"), "coat": ((40, 46, 38), "heavy"), "shoe": ((30, 27, 25), "leather")},
        "layers": [Layer("skin", flesh, k=0.020), Layer("trousers", trousers, wrinkle=0.008, k=0.012), Layer("vest", vest, wrinkle=0.006),
                   Layer("coat", coat + lapels, [Opening(0.78, 0.085, 1.40, 0.060, 0.0)], wrinkle=0.012),
                   Layer("skin", [Cone("Neck", (0, 1.43, -0.018), (0, 1.52, -0.016), 0.043)])],
        "wounds": Wounds([belly], [Layer("gut", entrails((0.012, 1.110, 0.082), (0.036, 0.034, 0.012), 9, rng) + [Cone("Trunk", (0.03, 1.07, 0.09), (0.036, 0.985, 0.112), 0.014, 0.012), Cone("Trunk", (0.036, 0.985, 0.112), (0.016, 0.955, 0.112), 0.012, 0.010)], k=0.004)]),
        "face": FACE | {"wide": 0.93, "long": 0.012, "brow": 0.0125, "cheek": 0.018, "hollow": 1.25, "nose": 0.95, "jaw": 0.92, "chin": 0.015, "open": 17, "mouth": 0.025, "neck": 0.043, "ears": 1.1},
        "locks": locks(0.006, [([(0.045, 1.79, -0.01), (0.079, 1.745, 0.005), (0.081, 1.690, -0.005)], 0.015), ([(-0.045, 1.79, -0.01), (-0.079, 1.745, 0.0), (-0.080, 1.675, -0.012)], 0.017),
                               ([(0.03, 1.74, -0.085), (0.034, 1.65, -0.092), (0.026, 1.565, -0.080)], 0.030), ([(-0.03, 1.74, -0.085), (-0.036, 1.65, -0.090), (-0.034, 1.545, -0.078)], 0.030),
                               ([(-0.02, 1.80, 0.02), (0.02, 1.795, 0.060), (0.042, 1.755, 0.078)], 0.013)], FACE | {"wide": 0.93}),
    }


def walker_female_a(rng):
    """A woman in a long open cardigan over a vest and trousers; long hair over her face."""
    trunk = WOMAN
    flesh = [Loft(trunk)] + shoulders(-0.004, 0.033, 1, 0.030) + chest(0.044)
    drop = lambda s: 0.030 if s == 1 else -HUNCH
    flesh += both(lambda side, s: arm_flesh(side, s, (0.041, 0.035, 0.029, 0.031, 0.0155), drop=drop(s)) + leg_flesh(side, s, (0.075, 0.044, 0.038, 0.025)))
    trousers = [grown(trunk, 0.005, 0.890, 1.05)] + both(lambda side, s: trouser_leg(side, s, (0.080, 0.055, 0.044), 0.10 if s == 1 else 0.16, 0.03))
    vest = [grown(trunk, 0.007, 0.960, 1.400, ragged=0.03)] + chest(0.050) + both(lambda side, s: [Cone("Spine2", (s * 0.075, 1.38, 0.070), (s * 0.085, 1.46, 0.0), 0.017), Cone("Spine2", (s * 0.085, 1.46, 0.0), (s * 0.075, 1.39, -0.085), 0.017)])
    knit = [grown(trunk, [(0.93, 0.034), (1.05, 0.042), (1.14, 0.046), (1.3, 0.030), (1.5, 0.018)], 0.930, 1.474)] + shoulders(-0.002, 0.048, 1, 0.030) + chest(0.056)
    knit += both(lambda side, s: sleeve(side, s, (0.056, 0.053, 0.052, 0.054), 1.97 if s == 1 else 1.86, drop=drop(s), ragged=0.02))
    edge = both(lambda side, s: [Cone("Trunk", (s * 0.058, 1.480, -0.035), (s * 0.068, 1.440, 0.050), 0.016), Cone("Trunk", (s * 0.068, 1.440, 0.050), (s * 0.078, 1.300, 0.118), 0.016),
                                 Cone("Trunk", (s * 0.078, 1.300, 0.118), (s * 0.080, 1.100, 0.118), 0.016), Cone("Trunk", (s * 0.080, 1.100, 0.118), (s * 0.084, 0.945, 0.124), 0.016), Cone("Trunk", (s * 0.058, 1.480, -0.035), (0, 1.488, -0.066), 0.016)])
    side = Ball("Trunk", (0.112, 1.165, 0.062), (0.052, 0.062, 0.055))
    return {
        "arms": ((0.061, 0), (0.054, 0)), "drops": (0.026, 0), "skin": (112, 103, 90), "hair": (46, 32, 24), "hand": (0.90, 0.008, 0.0155), "shoes": (0.93, 0.93), "shaft": 0.115,
        "looks": {"trousers": ((38, 40, 50), "denim"), "vest": ((112, 104, 92), "plain"), "knit": ((82, 72, 60), "knit"), "shoe": ((52, 46, 42), "leather")},
        "layers": [Layer("skin", flesh, k=0.020), Layer("trousers", trousers, wrinkle=0.006, k=0.012), Layer("vest", vest, wrinkle=0.005),
                   Layer("knit", knit + edge, [Opening(0.92, 0.080, 1.40, 0.062, 0.0)], wrinkle=0.009),
                   Layer("skin", [Cone("Neck", (0, 1.42, -0.018), (0, 1.52, -0.016), 0.041)])],
        "wounds": Wounds([side], [Layer("bone", ribs(1, (1.195, 1.165), 0.150, 0.085, 0.0075), k=0.004)]),
        "drape": ("knit", dict(rings=[(1.020, 0.172, 0.126, -0.013), (0.930, 0.202, 0.150, -0.014), (0.780, 0.212, 0.162, -0.016), (0.610, 0.220, 0.172, -0.020), (0.440, 0.228, 0.180, -0.026)],
                               around=22, gap=0.50, thick=0.020, ragged=0.035, tears=((2.2, 0.15, 0.25), (4.4, 0.10, 0.2)), flutes=0.055)),
        "face": FACE | {"wide": 0.96, "brow": 0.010, "cheek": 0.0195, "hollow": 0.55, "nose": 0.85, "jaw": 0.90, "chin": 0.0145, "open": 3, "mouth": 0.022, "neck": 0.042, "ears": 0.8},
        "locks": locks(0.012, [([(0.035, 1.80, 0.02), (0.086, 1.72, 0.040), (0.090, 1.600, 0.035), (0.083, 1.470, 0.055)], 0.024), ([(-0.03, 1.80, 0.02), (-0.074, 1.735, 0.062), (-0.066, 1.620, 0.082), (-0.060, 1.450, 0.092)], 0.025),
                               ([(0.05, 1.77, -0.05), (0.092, 1.67, -0.040), (0.098, 1.53, -0.045), (0.088, 1.370, -0.075)], 0.034), ([(-0.05, 1.77, -0.05), (-0.092, 1.67, -0.040), (-0.100, 1.52, -0.040), (-0.095, 1.400, -0.070)], 0.034),
                               ([(0.0, 1.78, -0.08), (0.02, 1.66, -0.105), (0.02, 1.52, -0.115), (0.015, 1.345, -0.130)], 0.046), ([(-0.04, 1.74, -0.085), (-0.05, 1.62, -0.100), (-0.05, 1.50, -0.110), (-0.045, 1.375, -0.125)], 0.038)], FACE | {"wide": 0.96}, 0.024),
    }


def walker_female_b(rng):
    """A summer dress, torn and stiff with dirt; bare arms and legs, one shoe, hair in a coming-down knot."""
    trunk = [(y, wide - 0.004, deep - 0.002, z) for y, wide, deep, z in WOMAN]
    flesh = [Loft(trunk)] + shoulders(-0.004, 0.032, -1, 0.032) + chest(0.041, z=0.068)
    drop = lambda s: 0.032 if s == -1 else -HUNCH
    flesh += both(lambda side, s: arm_flesh(side, s, (0.041, 0.034, 0.028, 0.030, 0.0155), drop=drop(s)) + leg_flesh(side, s, (0.076, 0.047, 0.048, 0.026)))
    dress = [grown(trunk, [(1.0, 0.012), (1.1, 0.008), (1.5, 0.008)], 1.000, 1.455)] + shoulders(-0.004, 0.039, -1, 0.032) + chest(0.048, z=0.068)
    dress += [grown(trunk, 0.004, 0.880, 1.010)] + both(lambda side, s: trouser_leg(side, s, (0.081, 0.06, 0.066), 0.70))  # a slip under the skirt
    dress += sleeve("Left", 1, (0.050, 0.05, 0.05, 0.054), 0.42, drop=-HUNCH, ragged=0.02) + sleeve("Right", -1, (0.050, 0.05, 0.05, 0.053), 0.22, drop=0.032, ragged=0.03)
    belt = [grown(trunk, 0.016, 1.090, 1.130)]
    arm = AT["LeftForeArm"] + (AT["LeftHand"] - AT["LeftForeArm"]) * 0.40
    return {
        "arms": ((0.044, 0), (0.049, 0)), "drops": (0, 0.028), "skin": (108, 101, 92), "hair": (74, 60, 40), "hand": (0.90, 0.012, 0.0155), "shoes": (None, 0.93), "shaft": 0.115,
        "looks": {"dress": ((78, 40, 40), "plain"), "belt": ((40, 30, 26), "leather"), "shoe": ((58, 44, 38), "leather")},
        "layers": [Layer("skin", flesh, k=0.020), Layer("dress", dress, [Ball("Trunk", (0, 1.475, 0.070), (0.062, 0.060, 0.060))], wrinkle=0.006), Layer("belt", belt)],
        "wounds": Wounds([Ball("LeftForeArm", arm + (0.022, 0, 0.014), (0.026, 0.055, 0.026)), Ball("RightLeg", (-0.125, 0.36, 0.030), (0.030, 0.060, 0.032)), Ball("Trunk", (-0.105, 1.395, 0.062), (0.045, 0.042, 0.040))],
                         [Layer("bone", [Cone("LeftForeArm", arm + (-0.012, 0.062, 0.004), arm + (0.017, -0.062, 0.004), 0.0095)], k=0.004)]),
        "drape": ("dress", dict(rings=[(1.095, 0.124, 0.090, -0.005), (1.000, 0.172, 0.126, -0.012), (0.880, 0.196, 0.148, -0.014), (0.740, 0.214, 0.166, -0.014), (0.560, 0.236, 0.186, -0.014)],
                                around=26, thick=0.020, ragged=0.030, tears=((0.7, 0.17, 0.28), (3.6, 0.10, 0.22)), flutes=0.085)),
        "face": FACE | {"wide": 1.0, "long": -0.004, "brow": 0.0105, "cheek": 0.0175, "hollow": 1.0, "nose": 0.8, "nose_x": -0.003, "jaw": 0.96, "chin": 0.0135, "open": 11, "mouth": 0.025, "neck": 0.040, "ears": 0.85,
                        "wounds": (((-0.052, 1.640, 0.074), (0.026, 0.030, 0.026)),)},
        "locks": locks(0.010, [([(0.03, 1.76, -0.07), (0.02, 1.775, -0.125), (-0.005, 1.745, -0.135)], 0.046), ([(0.04, 1.80, 0.02), (0.080, 1.735, 0.045), (0.084, 1.630, 0.036), (0.078, 1.555, 0.048)], 0.017),
                               ([(-0.03, 1.80, 0.01), (-0.076, 1.755, 0.020), (-0.084, 1.700, -0.010)], 0.017), ([(-0.03, 1.72, -0.09), (-0.045, 1.62, -0.080), (-0.050, 1.50, -0.075)], 0.020),
                               ([(0.0, 1.80, 0.03), (-0.030, 1.785, 0.062), (-0.052, 1.745, 0.072)], 0.014)], FACE),
    }


def brute_male(rng):
    """All back, neck and arms on short thick legs; the vest has burst and hangs from one shoulder."""
    trunk = [(0.830, 0.166, 0.134, -0.010), (0.920, 0.178, 0.142, -0.002), (1.030, 0.186, 0.158, 0.006), (1.140, 0.190, 0.158, 0.000), (1.250, 0.198, 0.160, -0.014),
             (1.340, 0.205, 0.164, -0.028), (1.420, 0.205, 0.146, -0.040), (1.500, 0.150, 0.108, -0.045), (1.560, 0.092, 0.080, -0.036)]
    hump = [Ball("Spine2", (0.05, 1.430, -0.125), (0.130, 0.105, 0.075)), Ball("Spine2", (-0.075, 1.415, -0.115), (0.110, 0.095, 0.070))]
    slope = both(lambda side, s: [Cone(side + "Shoulder", (s * 0.060, 1.545, -0.035), (s * 0.200, 1.475, -0.022), 0.060, 0.074)])
    pecs = both(lambda side, s: [Ball("Trunk", (s * 0.080, 1.350, 0.098), (0.084, 0.064, 0.046))])
    arms = arm_flesh("Left", 1, (0.092, 0.080, 0.062, 0.078, 0.039), out=0.050) + arm_flesh("Right", -1, (0.100, 0.092, 0.070, 0.090, 0.043), out=0.058)
    flesh = [Loft(trunk)] + hump + slope + pecs + arms + both(lambda side, s: leg_flesh(side, s, (0.108, 0.074, 0.078, 0.044)))
    trousers = [grown(trunk, 0.010, 0.840, 1.010)] + both(lambda side, s: trouser_leg(side, s, (0.132, 0.106, 0.104), 0.17 if s == 1 else 0.11, 0.05))
    vest = [grown(trunk, [(0.83, 0.052), (0.92, 0.040), (1.0, 0.020), (1.4, 0.011)], 0.865, 1.400, ragged=0.06)] + [Ball("Trunk", s.c, s.r + 0.010) for s in pecs] + [Strap([Loft(trunk)] + hump + slope + pecs, 0.034, 0.082, 0.142, 1.36, 0.013)]
    vest += [Ball("Trunk", s.c, s.r + 0.009) for s in hump]
    tears = [Ball("Trunk", (-0.150, 1.330, 0.130), (0.115, 0.100, 0.110)), Ball("Trunk", (-0.100, 1.440, -0.170), (0.130, 0.095, 0.100)), Ball("Trunk", (0.130, 1.050, 0.140), (0.060, 0.050, 0.070))]
    return {
        "arms": ((0.086, 0.050), (0.096, 0.058)), "skin": (90, 76, 67), "hair": (30, 26, 24), "hand": (1.95, 0.012, 0.039, 0.043), "shoes": (1.22, 1.22), "shaft": 0.19,
        "looks": {"trousers": ((52, 50, 40), "work"), "vest": ((60, 62, 63), "plain"), "shoe": ((34, 29, 25), "leather")},
        "layers": [Layer("skin", flesh, k=0.034), Layer("trousers", trousers, wrinkle=0.011, k=0.014), Layer("vest", vest, tears, wrinkle=0.007),
                   Layer("skin", [Cone("Neck", (0, 1.50, -0.030), (0, 1.60, -0.012), 0.088, 0.076)])],
        "wounds": Wounds([Ball("Trunk", (-0.115, 1.205, 0.140), (0.062, 0.070, 0.055)), Ball("RightArm", (-0.360, 1.350, 0.040), (0.050, 0.075, 0.050))],
                         [Layer("bone", ribs(-1, (1.232, 1.195), 0.168, 0.148, 0.010), k=0.004)]),
        "face": FACE | {"wide": 1.02, "brow": 0.0185, "cheek": 0.018, "hollow": 0.35, "nose": 1.35, "nose_x": -0.004, "jaw": 1.22, "chin": 0.022, "open": 7, "mouth": 0.029, "neck": 0.066, "ears": 0.8, "size": 0.90, "at": (0, -0.012, 0.018),
                        "wounds": (((-0.040, 1.755, 0.062), (0.030, 0.026, 0.030)),)},
        "locks": None,
    }


def brute_female(rng):
    """Heavy from the hips up: a burst sweatshirt over a huge sloping back, one swollen arm, cut-off trousers."""
    trunk = [(0.800, 0.150, 0.120, -0.016), (0.890, 0.212, 0.168, -0.012), (0.990, 0.232, 0.180, 0.000), (1.090, 0.216, 0.176, 0.010), (1.200, 0.190, 0.158, 0.000),
             (1.310, 0.178, 0.152, -0.020), (1.410, 0.168, 0.136, -0.040), (1.490, 0.128, 0.104, -0.046), (1.545, 0.080, 0.076, -0.036)]
    hump = [Ball("Spine2", (0.0, 1.400, -0.130), (0.150, 0.135, 0.090))]
    slope = both(lambda side, s: [Cone(side + "Shoulder", (s * 0.050, 1.520, -0.035), (s * 0.190, 1.440, -0.020), 0.054, 0.062)])
    bust = chest(0.082, 1.285, 0.088, 0.098)
    arms = arm_flesh("Left", 1, (0.092, 0.094, 0.076, 0.094, 0.038), out=0.060) + arm_flesh("Right", -1, (0.072, 0.064, 0.050, 0.062, 0.034), out=0.034)
    flesh = [Loft(trunk)] + hump + slope + bust + arms + both(lambda side, s: leg_flesh(side, s, (0.118, 0.080, 0.086, 0.040)))
    trousers = [grown(trunk, 0.008, 0.810, 1.000)] + both(lambda side, s: trouser_leg(side, s, (0.138, 0.110, 0.112), 0.33 if s == 1 else 0.39, 0.06))
    top = [grown(trunk, [(0.85, 0.045), (0.92, 0.024), (1.1, 0.016), (1.5, 0.012)], 0.855, 1.500, ragged=0.07)] + [Ball("Trunk", s.c, s.r + 0.012) for s in hump + bust]
    top += both(lambda side, s: [Cone(side + "Shoulder", (s * 0.050, 1.505, -0.035), (s * 0.190, 1.440, -0.020), 0.068, 0.078)])
    top += sleeve("Left", 1, (0.102, 0.10, 0.09, 0.104), 0.34, out=0.060, ragged=0.05) + sleeve("Right", -1, (0.083, 0.078, 0.066, 0.066), 1.45, out=0.034, ragged=0.04)
    tears = [Ball("Trunk", (0.060, 1.420, -0.215), (0.080, 0.130, 0.070)), Ball("Trunk", (-0.170, 0.960, 0.110), (0.080, 0.070, 0.090)), Ball("Trunk", (0, 1.500, 0.060), (0.075, 0.075, 0.070))]
    return {
        "arms": ((0.098, 0.060), (0.076, 0.034)), "skin": (94, 86, 75), "hair": (40, 30, 26), "hand": (1.75, 0.014, 0.038, 0.034), "shoes": (None, 1.10), "shaft": 0.13,
        "looks": {"trousers": ((40, 42, 50), "denim"), "top": ((66, 70, 62), "heavy"), "shoe": ((40, 34, 30), "leather")},
        "layers": [Layer("skin", flesh, k=0.034), Layer("trousers", trousers, wrinkle=0.009, k=0.014), Layer("top", top, tears, wrinkle=0.012),
                   Layer("skin", [Cone("Neck", (0, 1.48, -0.030), (0, 1.58, -0.014), 0.072, 0.062)])],
        "wounds": Wounds([Ball("Trunk", (0.110, 1.090, 0.165), (0.070, 0.060, 0.060)), Ball("LeftArm", (0.345, 1.260, 0.050), (0.045, 0.080, 0.045))],
                         [Layer("gut", entrails((0.110, 1.095, 0.160), (0.040, 0.026, 0.012), 8, rng, 0.016), k=0.004)]),
        "face": FACE | {"wide": 1.05, "long": -0.006, "brow": 0.013, "cheek": 0.022, "hollow": 0.1, "nose": 1.0, "jaw": 1.12, "chin": 0.018, "open": 14, "mouth": 0.028, "neck": 0.056, "ears": 0.8, "size": 0.90, "at": (0, -0.010, 0.016),
                        "eyes": (1,), "wounds": (((-0.036, 1.690, 0.082), (0.024, 0.024, 0.028)),)},
        "locks": locks(0.009, [([(0.0, 1.79, -0.05), (0.0, 1.80, -0.095), (0.01, 1.765, -0.120)], 0.034), ([(0.05, 1.78, 0.0), (0.082, 1.71, 0.030), (0.084, 1.620, 0.040)], 0.017),
                               ([(-0.05, 1.78, 0.0), (-0.083, 1.70, 0.010), (-0.090, 1.590, 0.010)], 0.020), ([(0.03, 1.70, -0.09), (0.05, 1.62, -0.10), (0.05, 1.55, -0.115)], 0.022)],
                       FACE | {"wide": 1.05, "size": 0.90, "at": (0, -0.010, 0.016)}),
    }


def sprinter_male(rng):
    """A marathon runner starved to string: singlet with his number still pinned on, split shorts, running shoes."""
    starved = lambda y: 0.020 * np.exp(-((y - 1.115) / 0.065) ** 2)
    trunk = [(y, wide - (0.032 if y > 1.1 else 0.044) - 0.3 * starved(y), deep - 0.024 - starved(y), z) for y, wide, deep, z in MAN]
    low, high = dict(drop=0.022), dict(drop=-HUNCH)
    slope = shoulders(0.0, 0.029, -1, 0.022)
    bones = both(lambda side, s: [Cone("Spine2", (s * 0.016, 1.424, 0.047), (s * 0.070, 1.436, 0.040), 0.0085, 0.0075), Cone("Spine2", (s * 0.070, 1.436, 0.040), (s * 0.140, 1.448, 0.006), 0.0075, 0.0085)])
    flesh = [Loft(trunk)] + slope + bones + both(lambda side, s: [Cone("Spine2", (s * 0.045, 1.418, -0.004), (s * 0.130, 1.426, -0.010), 0.034, 0.030)])
    flesh += both(lambda side, s: arm_flesh(side, s, (0.036, 0.0285, 0.0265, 0.0275, 0.0150), **(low if s == -1 else high)) + leg_flesh(side, s, (0.056, 0.039, 0.040, 0.0235)))
    shorts = [grown(trunk, 0.009, 0.870, 1.065)] + both(lambda side, s: trouser_leg(side, s, (0.066, 0.06, 0.075), 0.785 if s == 1 else 0.760, 0.02))
    vest = [grown(trunk, [(1.02, 0.013), (1.12, 0.009), (1.42, 0.006)], 1.030, 1.385, ragged=0.05)]
    vest += [Strap([Loft(trunk)] + slope, 0.020, a, b, 1.34, 0.007) for a, b in ((0.048, 0.092), (-0.092, -0.048))]
    bib = [Shell("Spine1", vest[:1], 0.012, 0.005, (-0.066, 1.215, 0.0), (0.064, 1.330, 0.3), 0.10)]
    socks = both(lambda side, s: [Between(Cone(side + "Leg", AT[side + "Foot"] + (0, 0.12, 0.0), AT[side + "Foot"], 0.034, 0.0285), high=0.185 if s == 1 else 0.150)])
    place = face_place(FACE | {"size": 0.95})
    return {
        "arms": ((0.040, 0), (0.040, 0)), "drops": (0, 0.018), "drips": True, "skin": (106, 92, 80), "hair": (30, 25, 22), "hand": (0.94, 0.014, 0.0150), "shoes": (0.95, 0.95), "shaft": 0.115,
        "looks": {"shorts": ((34, 38, 52), "sport"), "vest": ((78, 50, 34), "plain"), "bib": ((120, 114, 98), "number"), "sock": ((96, 92, 82), "plain"), "shoe": ((66, 62, 60), "leather")},
        "layers": [Layer("skin", flesh, k=0.018), Layer("shorts", shorts, wrinkle=0.006, k=0.012), Layer("vest", vest, [Ball("Trunk", (0.105, 1.150, 0.060), (0.050, 0.070, 0.070))], wrinkle=0.004),
                   Layer("bib", bib), Layer("sock", socks), Layer("skin", [Cone("Neck", (0, 1.43, -0.018), (0, 1.52, -0.016), 0.031)])],
        "wounds": Wounds([Ball("Trunk", (0.086, 1.185, 0.064), (0.044, 0.058, 0.042)), Ball("RightUpLeg", (-0.140, 0.660, 0.045), (0.030, 0.058, 0.030))], [Layer("bone", ribs(1, (1.215, 1.188, 1.161), 0.096, 0.056, 0.0065), k=0.004)]),
        "face": FACE | {"wide": 0.92, "long": 0.010, "brow": 0.0125, "cheek": 0.0175, "hollow": 1.35, "nose": 1.05, "jaw": 0.90, "chin": 0.0145, "open": 21, "mouth": 0.027, "neck": 0.038, "ears": 1.0, "size": 0.95},
        "wrap": ("sock", Layer("sock", [Shell("Head", [Ball("Head", place((0, 1.717, -0.009)), np.array((0.073 * 0.92 + 0.004, 0.090, 0.094)) * 0.95)], 0.01, 0.0075, place((-0.15, 1.724, -0.15)), place((0.15, 1.752, 0.15)), 0.10)]), 260),
        "locks": locks(0.005, [([(0.0, 1.775, -0.040), (0.004, 1.785, -0.062), (0.004, 1.765, -0.088)], 0.018),
                               ([(-0.030, 1.72, -0.080), (-0.034, 1.670, -0.092), (-0.026, 1.625, -0.082)], 0.021), ([(0.026, 1.72, -0.082), (0.030, 1.675, -0.092), (0.026, 1.640, -0.082)], 0.021)], FACE | {"wide": 0.92, "size": 0.95}),
    }


def sprinter_female(rng):
    """A jogger: torn cropped top, bare hollow belly, leggings gone at one knee, a short low ponytail."""
    starved = lambda y: 0.014 * np.exp(-((y - 1.13) / 0.07) ** 2)
    trunk = [(y, wide - 0.026 - 0.4 * starved(y), deep - 0.018 - starved(y), z) for y, wide, deep, z in WOMAN]
    slope = shoulders(-0.004, 0.027, 1, 0.024)
    drop = lambda s: 0.024 if s == 1 else -HUNCH
    bones = both(lambda side, s: [Cone("Spine2", (s * 0.016, 1.416, 0.041), (s * 0.068, 1.428, 0.035), 0.0080, 0.0070), Cone("Spine2", (s * 0.068, 1.428, 0.035), (s * 0.135, 1.440, 0.002), 0.0070, 0.0080)])
    flesh = [Loft(trunk)] + slope + bones + chest(0.034, z=0.058) + both(lambda side, s: [Cone("Spine2", (s * 0.045, 1.410, -0.004), (s * 0.128, 1.420, -0.012), 0.031, 0.028)])
    flesh += both(lambda side, s: arm_flesh(side, s, (0.034, 0.0265, 0.0245, 0.0255, 0.0140), drop=drop(s)) + leg_flesh(side, s, (0.066, 0.040, 0.0375, 0.0240)))
    tights = [grown(trunk, 0.006, 0.870, 1.045)] + both(lambda side, s: trouser_leg(side, s, (0.070, 0.0465, 0.0420 if s == 1 else 0.0480), 0.165 if s == 1 else 0.385, 0.03))
    waist = [grown(trunk, 0.0095, 1.012, 1.050)]
    top = [grown(trunk, [(1.18, 0.009), (1.42, 0.006)], 1.205, 1.375, ragged=0.03)] + chest(0.041, z=0.058)
    top += [Strap([Loft(trunk)] + slope, 0.020, a, b, 1.33, 0.0065) for a, b in ((0.050, 0.082), (-0.082, -0.050))]
    face = FACE | {"wide": 0.93, "long": 0.004, "brow": 0.0100, "cheek": 0.0195, "hollow": 1.2, "nose": 0.8, "nose_x": 0.003, "jaw": 0.88, "chin": 0.0130, "open": 14, "mouth": 0.024, "neck": 0.035, "ears": 0.85, "size": 0.95,
                   "wounds": (((0.050, 1.632, 0.070), (0.024, 0.024, 0.026)),)}
    return {
        "arms": ((0.038, 0), (0.038, 0)), "drops": (0.020, 0), "drips": True, "skin": (110, 96, 86), "hair": (52, 30, 20), "hand": (0.86, 0.016, 0.0140), "shoes": (0.90, None), "shaft": 0.115,
        "looks": {"tights": ((36, 34, 42), "sport"), "waist": ((58, 36, 50), "plain"), "top": ((58, 36, 50), "plain"), "shoe": ((78, 74, 72), "leather")},
        "layers": [Layer("skin", flesh, k=0.018), Layer("tights", tights, [Ball("LeftLeg", (0.112, 0.535, 0.060), (0.040, 0.034, 0.045)), Ball("LeftLeg", (0.128, 0.488, 0.050), (0.028, 0.044, 0.045)), Ball("LeftUpLeg", (0.076, 0.600, 0.060), (0.022, 0.036, 0.040))], wrinkle=0.0025, k=0.012), Layer("waist", waist),
                   Layer("top", top, [Ball("Trunk", (-0.090, 1.200, 0.060), (0.060, 0.050, 0.070))], wrinkle=0.003), Layer("skin", [Cone("Neck", (0, 1.42, -0.018), (0, 1.52, -0.016), 0.029)])],
        "wounds": Wounds([Ball("Trunk", (-0.086, 1.135, 0.050), (0.034, 0.044, 0.036)), Ball("RightLeg", (-0.128, 0.300, 0.012), (0.026, 0.055, 0.034)), Ball("LeftLeg", (0.112, 0.522, 0.080), (0.022, 0.026, 0.018)), Ball("LeftArm", (0.262, 1.330, 0.012), (0.022, 0.044, 0.026))],
                         [Layer("bone", ribs(-1, (1.160, 1.135), 0.076, 0.049, 0.0062), k=0.004)]),
        "face": face,
        "locks": locks(0.007, [([(0.0, 1.715, -0.090), (0.0, 1.712, -0.122), (0.002, 1.680, -0.128)], 0.026), ([(0.002, 1.690, -0.122), (0.006, 1.620, -0.112), (0.012, 1.530, -0.078)], 0.032),
                               ([(0.035, 1.79, 0.030), (0.070, 1.740, 0.055), (0.076, 1.660, 0.050)], 0.012), ([(-0.035, 1.79, 0.030), (-0.060, 1.765, 0.050), (-0.074, 1.715, 0.040)], 0.012)], face),
    }


def bad_leg(thigh, knee, calf, ankle):
    """The swollen left leg of a limper: lumps that sit off the line of the bones."""
    hip, k, foot = (AT["Left" + n] for n in ("UpLeg", "Leg", "Foot"))
    return [
        Cone("LeftUpLeg", hip + (0.008, -0.03, -0.004), k + (0.012, 0.07, 0.004), thigh, thigh * 0.45 + knee * 0.45), Ball("LeftLeg", k + (0.010, 0.0, 0.012), (knee, knee * 0.80, knee * 1.05)),
        # The thigh owns the swollen knee down to the joint, so the leg bends and parts there.
        Between(Ball("LeftUpLeg", k + (0.010, 0.002, 0.013), (knee * 1.05, knee * 0.86, knee * 1.09)), low=k[1]),
        Ball("LeftLeg", k + (0.016, -0.145, -0.018), (calf, 0.135, calf * 1.12)), Ball("LeftLeg", k + (0.004, -0.255, 0.004), (calf * 0.86, 0.105, calf * 0.88)),
        Cone("LeftLeg", k + (0.006, -0.22, -0.004), foot + (0, 0.012, 0), calf * 0.86, ankle),
    ]


def limper_male(rng):
    """Hood up, short heavy jacket; the trouser leg is cut away over a rotten swollen leg tied to two sticks."""
    out, slant = 0.050, 0.26
    lean = lambda shape: Leaning(shape, out, slant)
    trunk = [(y, wide - 0.012, deep - 0.014, z) for y, wide, deep, z in MAN]
    low, high = dict(drop=0.040), dict(drop=-HUNCH)
    flesh = [lean(Loft(trunk)), Ball("Hips", (0.110, 0.965, -0.012), (0.082, 0.085, 0.092))] + shoulders(0.0, 0.040, 1, 0.040)
    flesh += both(lambda side, s: arm_flesh(side, s, (0.041, 0.034, 0.029, 0.031, 0.0170), **(low if s == 1 else high))) + leg_flesh("Right", -1, (0.056, 0.038, 0.034, 0.024)) + bad_leg(0.082, 0.095, 0.107, 0.048)
    trousers = [lean(grown(trunk, 0.013, 0.872, 1.085)), Ball("Hips", (0.110, 0.965, -0.012), (0.089, 0.092, 0.099))] + trouser_leg("Left", 1, (0.100, 0.10, 0.102), 0.670, 0.05) + trouser_leg("Right", -1, (0.065, 0.052, 0.058), 0.080, 0.02)
    jacket = [lean(grown(trunk, [(1.0, 0.020), (1.05, 0.030), (1.12, 0.036), (1.3, 0.028), (1.5, 0.016)], 1.005, 1.478))] + shoulders(0.002, 0.052, 1, 0.040)
    jacket += both(lambda side, s: sleeve(side, s, (0.073 if s == 1 else 0.069, 0.064, 0.058, 0.062), 0.62 if s == 1 else 0.44, ragged=0.03, drop=0.022 if s == 1 else -HUNCH))
    band = [lean(grown(trunk, 0.028, 0.970, 1.020))]
    hood = [Cone("Spine2", (s * 0.070, 1.485, 0.012), (0, 1.492, -0.078), 0.026) for s in (1, -1)] + [Cone("Spine2", (s * 0.070, 1.485, 0.012), (s * 0.022, 1.440, 0.078), 0.024, 0.016) for s in (1, -1)]
    knee, foot = AT["LeftLeg"], AT["LeftFoot"]
    sticks = [Cone("LeftLeg", knee + (x, -0.035, z), foot + (x * 0.72, 0.075, z), 0.0145) for x, z in ((0.134, 0.010), (-0.096, 0.022))]
    ties = [Between(Ball("LeftLeg", knee + (0.018, -at, -0.010), (wide, 0.30, deep)), knee[1] - at - 0.021, knee[1] - at + 0.021) for at, wide, deep in ((0.115, 0.138, 0.124), (0.300, 0.112, 0.092))]
    face = FACE | {"wide": 1.03, "brow": 0.0170, "cheek": 0.0165, "hollow": 0.75, "nose": 1.35, "nose_x": -0.005, "jaw": 1.08, "chin": 0.0195, "open": 9, "mouth": 0.028, "neck": 0.052, "ears": 0.7,
                   "wounds": (((-0.030, 1.632, 0.086), (0.018, 0.020, 0.020)),)}
    rim = [(0.0, 1.796, 0.066), (0.056, 1.768, 0.066), (0.077, 1.700, 0.056), (0.070, 1.625, 0.054), (0.050, 1.568, 0.056), (0.0, 1.540, 0.060)]  # the hem round his face
    cowl = [Ball("Head", (0, 1.712, -0.018), (0.094, 0.104, 0.108)), Ball("Head", (0, 1.622, -0.030), (0.080, 0.100, 0.092)), Cone("Head", (0, 1.762, -0.020), (0, 1.712, -0.132), 0.056, 0.018)]
    cowl += both(lambda side, s: [Ball("Head", (s * 0.062, 1.668, 0.000), (0.034, 0.056, 0.055)), Ball("Head", (s * 0.056, 1.606, 0.022), (0.030, 0.050, 0.046))])  # over his ears and jaw
    hem = both(lambda side, s: [Cone("Head", (s * a[0], *a[1:]), (s * b[0], *b[1:]), 0.0145) for a, b in zip(rim, rim[1:])])
    cowl += [Ball("Head", (0, 1.555, -0.018), (0.078, 0.058, 0.082))]  # drawn in round his neck
    cowl = Layer("jacket", cowl + hem, [Ball("Head", (0, 1.676, 0.120), (0.058, 0.094, 0.105))], k=0.014, wrinkle=0.012)
    return {
        "arms": ((0.071, 0), (0.066, 0)), "drops": (0.034, 0), "skin": (104, 94, 80), "hair": (34, 30, 28), "hand": (1.04, 0.006, 0.0165), "shoes": (None, 1.0), "shaft": 0.115, "bare": 1.18, "reach": 1.2, "splay": {"Left": 34}, "swollen": 0.80,
        "looks": {"trousers": ((58, 52, 44), "work"), "jacket": ((48, 54, 62), "heavy"), "band": ((34, 37, 42), "knit"), "wood": ((112, 104, 92), "wood"), "tie": ((118, 112, 100), "plain"), "shoe": ((38, 31, 26), "leather")},
        "layers": [Layer("skin", flesh, k=0.024), Layer("trousers", trousers, wrinkle=0.008, k=0.012), Layer("jacket", jacket, wrinkle=0.011), Layer("band", band), Layer("jacket", hood, k=0.02), Layer("wood", sticks, k=0.004), Layer("tie", ties, k=0.004),
                   Layer("skin", [Cone("Neck", (0, 1.44, -0.018), (0, 1.52, -0.016), 0.050)])],
        "wounds": Wounds([Ball("LeftLeg", (0.128, 0.330, 0.092), (0.030, 0.050, 0.034)), Ball("Trunk", (-0.080, 1.300, 0.135), (0.044, 0.048, 0.044))], [Layer("bone", [Cone("LeftLeg", (0.118, 0.395, 0.050), (0.122, 0.268, 0.050), 0.0115)], k=0.004)]),
        "face": face, "wrap": ("jacket", cowl, 660), "hem": (Layer("band", hem, k=0.014), (34, 37, 42)), "locks": None,
    }


def limper_female(rng):
    """A raincoat over bare legs: one thin, in a rubber boot, the other swollen black from hip to toes."""
    out, slant = 0.036, 0.22
    lean = lambda shape: Leaning(shape, out, slant)
    trunk = [(y, wide + 0.002, deep + 0.004, z) for y, wide, deep, z in WOMAN]
    drop = lambda s: 0.038 if s == 1 else -HUNCH
    flesh = [lean(Loft(trunk)), Ball("Hips", (0.108, 0.960, -0.014), (0.080, 0.085, 0.092))] + shoulders(-0.004, 0.033, 1, 0.038) + chest(0.044)
    flesh += both(lambda side, s: arm_flesh(side, s, (0.041, 0.035, 0.029, 0.031, 0.0155), drop=drop(s))) + leg_flesh("Right", -1, (0.066, 0.040, 0.036, 0.025)) + bad_leg(0.094, 0.090, 0.102, 0.048)
    pants = [lean(grown(trunk, 0.005, 0.880, 1.03)), Ball("Hips", (0.108, 0.960, -0.014), (0.086, 0.091, 0.098))] + trouser_leg("Left", 1, (0.100, 0.1, 0.103), 0.74) + trouser_leg("Right", -1, (0.074, 0.06, 0.076), 0.72)
    coat = [lean(grown(trunk, [(0.80, 0.108), (0.95, 0.066), (1.1, 0.048), (1.25, 0.036), (1.36, 0.028), (1.5, 0.016)], 0.815, 1.474, ragged=0.02))] + shoulders(0.000, 0.049, 1, 0.038) + chest(0.054)
    coat += both(lambda side, s: sleeve(side, s, (0.060, 0.060, 0.062, 0.066), 1.72 if s == 1 else 1.66, drop=drop(s), ragged=0.015))
    collar = [Cone("Spine2", (s * 0.062, 1.488, 0.016), (0, 1.500, -0.070), 0.020) for s in (1, -1)] + [Cone("Spine2", (s * 0.062, 1.488, 0.016), (s * 0.030, 1.430, 0.088), 0.020, 0.013) for s in (1, -1)]
    foot = AT["RightFoot"]
    boot = [Between(Cone("RightLeg", foot + (-0.002, 0.245, 0.004), foot + (0, 0.040, 0), 0.064, 0.050), high=0.325), Cone("RightLeg", foot + (0, 0.040, 0), foot + (0, 0.004, 0), 0.050, 0.030), Between(Cone("RightLeg", foot + (-0.002, 0.245, 0.004), foot + (0, 0.15, 0), 0.069, 0.069), 0.300, 0.328)]
    face = FACE | {"wide": 1.04, "long": -0.004, "brow": 0.0115, "cheek": 0.0215, "hollow": 0.35, "nose": 1.0, "nose_x": 0.004, "jaw": 1.04, "chin": 0.0150, "open": 6, "mouth": 0.026, "neck": 0.042, "ears": 0.8,
                   "wounds": (((-0.045, 1.722, 0.066), (0.020, 0.024, 0.024)),)}
    return {
        "arms": ((0.062, 0), (0.058, 0)), "drops": (0.032, 0), "skin": (110, 100, 88), "hair": (62, 58, 52), "hand": (0.92, 0.008, 0.0155), "shoes": (None, 1.0), "shaft": 0.115, "bare": 1.20, "reach": 1.4, "splay": {"Left": 32}, "swollen": 0.92,
        "looks": {"pants": ((44, 40, 44), "plain"), "coat": ((78, 65, 34), "heavy"), "shoe": ((38, 46, 38), "leather")},
        "layers": [Layer("skin", flesh, k=0.024), Layer("pants", pants, k=0.012), Layer("coat", coat, [Ball("Trunk", (0.150, 0.800, 0.110), (0.055, 0.060, 0.100)), Ball("Trunk", (-0.012, 0.790, 0.190), (0.026, 0.100, 0.070))], wrinkle=0.010), Layer("coat", collar, k=0.014), Layer("shoe", boot, k=0.004),
                   Layer("skin", [Cone("Neck", (0, 1.42, -0.018), (0, 1.52, -0.016), 0.041)])],
        "wounds": Wounds([Ball("LeftLeg", (0.150, 0.395, 0.080), (0.036, 0.056, 0.040)), Ball("LeftUpLeg", (0.176, 0.690, 0.050), (0.032, 0.046, 0.034)), Ball("RightArm", (-0.262, 1.265, 0.050), (0.030, 0.050, 0.032))], []),
        "face": face,
        "locks": locks(0.012, [([(0.03, 1.80, 0.02), (0.084, 1.735, 0.030), (0.098, 1.650, 0.024), (0.088, 1.560, 0.034)], 0.031), ([(-0.03, 1.80, 0.02), (-0.084, 1.735, 0.026), (-0.098, 1.655, 0.020), (-0.092, 1.545, 0.026)], 0.031),
                               ([(0.04, 1.76, -0.06), (0.076, 1.67, -0.060), (0.066, 1.580, -0.052)], 0.034), ([(-0.04, 1.76, -0.06), (-0.076, 1.67, -0.060), (-0.066, 1.575, -0.052)], 0.034), ([(0.0, 1.78, -0.08), (0.0, 1.67, -0.098), (0.0, 1.570, -0.084)], 0.040),
                               ([(0.03, 1.80, 0.035), (0.0, 1.785, 0.068), (-0.032, 1.755, 0.076)], 0.014)], face, 0.026),
    }


# The head of a listener sits high on a long bare neck, over shoulders that have sunk.
LISTENING = {"eyes": (), "at": (0, 0.045, 0.004), "size": 0.93, "big_ears": (1.45, 55)}


def long_neck(r):
    """The foot of a listener's neck: it spreads into the shoulders."""
    return [Cone("Neck", (0, 1.400, -0.020), (0, 1.480, -0.018), r * 1.5, r), Cone("Neck", (0, 1.480, -0.018), (0, 1.52, -0.016), r)]


def listener_male(rng):
    """A hospital patient: gown to the knees, open behind, skull split from brow to crown, a bandage where his eyes were."""
    neck = long_neck(0.031)
    trunk = [(y, wide - 0.022, deep - 0.016, z) for y, wide, deep, z in MAN]
    drop = lambda s: 0.050 if s == 1 else 0.036
    sunk = lambda r: both(lambda side, s: [Cone(side + "Shoulder", (s * 0.034, 1.462, -0.022), (s * 0.160, 1.440 - drop(s), -0.014), r, r)])
    flesh = [Loft(trunk)] + sunk(0.033) + both(lambda side, s: arm_flesh(side, s, (0.040, 0.0315, 0.028, 0.030, 0.0160), drop=drop(s)) + leg_flesh(side, s, (0.064, 0.043, 0.040, 0.025)))
    gown = [grown(trunk, [(1.0, 0.020), (1.1, 0.016), (1.3, 0.014), (1.5, 0.008)], 1.000, 1.440)] + sunk(0.041)
    gown += both(lambda side, s: sleeve(side, s, (0.062, 0.056, 0.052, 0.066), 0.80 if s == 1 else 0.66, drop=drop(s) - 0.018, ragged=0.02))
    pants = [grown(trunk, 0.004, 0.880, 1.010)] + both(lambda side, s: trouser_leg(side, s, (0.067, 0.06, 0.064), 0.78))
    face = FACE | LISTENING | {"wide": 0.98, "long": 0.010, "brow": 0.0120, "cheek": 0.0165, "hollow": 1.1, "nose": 1.1, "jaw": 0.92, "chin": 0.0150, "open": 4, "mouth": 0.022, "neck": 0.036,
                               "wounds": (((0.006, 1.815, 0.008), (0.0190, 0.072, 0.080)),)}
    skull = [a for a in face_shapes(face | {"big_ears": (0.01, 0), "wounds": ()})[0] if isinstance(a, Ball)][:2]
    place = face_place(face)
    bandage = Layer("bandage", [Shell("Head", skull, 0.022, 0.0095, place((-0.15, 1.662, -0.15)), place((0.15, 1.712, 0.15)), 0.14), Shell("Head", skull, 0.022, 0.0075, place((-0.15, 1.676, -0.15)), place((0.15, 1.722, 0.15)), -0.12)], k=0.003)
    return {
        "arms": ((0.063, 0), (0.060, 0)), "drops": (0.044, 0.032), "drips": True, "skin": (106, 101, 92), "hair": (50, 46, 42), "hand": (1.0, 0.016, 0.0160), "shoes": (None, None), "shaft": 0.115,
        "looks": {"pants": ((60, 62, 60), "plain"), "gown": ((74, 82, 80), "dots"), "bandage": ((112, 104, 88), "bandage"), "shoe": ((0, 0, 0), "leather")},
        "layers": [Layer("skin", flesh, k=0.020), Layer("pants", pants), Layer("gown", gown, [Ball("Trunk", (0, 1.470, 0.060), (0.062, 0.060, 0.070))], wrinkle=0.007), Layer("skin", neck, k=0.010)],
        "wounds": Wounds([Ball("Trunk", (0.060, 1.215, 0.095), (0.044, 0.056, 0.044)), Ball("RightForeArm", (-0.322, 1.060, 0.012), (0.022, 0.056, 0.024))], [Layer("gut", entrails((0.060, 1.215, 0.078), (0.024, 0.030, 0.008), 7, rng, 0.012), k=0.004)]),
        "drape": ("gown", dict(rings=[(1.090, 0.130, 0.098, -0.004), (1.000, 0.154, 0.124, -0.012), (0.860, 0.160, 0.134, -0.008), (0.730, 0.158, 0.136, 0.000), (0.600, 0.154, 0.136, 0.006)],
                               around=26, thick=0.020, ragged=0.020, tears=((1.2, 0.07, 0.24),), flutes=0.045, gap=0.22, behind=True, legs=(0.32, 1.02, 0.16))),
        "face": face, "wrap": ("bandage", bandage, 420), "locks": None,
    }


def listener_female(rng):
    """Striped pyjamas far too wide, black holes for eyes, hair hacked off round her ears."""
    neck = long_neck(0.028)
    trunk = [(y, wide - 0.018, deep - 0.012, z) for y, wide, deep, z in WOMAN]
    drop = lambda s: 0.034 if s == 1 else 0.050
    sunk = lambda r: both(lambda side, s: [Cone(side + "Shoulder", (s * 0.030, 1.458, -0.022), (s * 0.158, 1.438 - drop(s), -0.014), r, r)])
    flesh = [Loft(trunk)] + sunk(0.029) + chest(0.036, 1.305) + both(lambda side, s: arm_flesh(side, s, (0.037, 0.029, 0.026, 0.028, 0.0145), drop=drop(s)) + leg_flesh(side, s, (0.066, 0.041, 0.037, 0.024)))
    trousers = [grown(trunk, 0.010, 0.880, 1.03)] + both(lambda side, s: trouser_leg(side, s, (0.086, 0.074, 0.090), 0.13 if s == 1 else 0.30, 0.03))
    top = [grown(trunk, [(0.88, 0.052), (1.0, 0.048), (1.15, 0.042), (1.3, 0.024), (1.5, 0.010)], 0.900, 1.436, ragged=0.02)] + sunk(0.041) + chest(0.046, 1.305)
    top += both(lambda side, s: sleeve(side, s, (0.064, 0.060, 0.062, 0.078), 0.86 if s == 1 else 1.66, drop=drop(s) - 0.020, ragged=0.03))
    lapels = both(lambda side, s: [Cone("Trunk", (s * 0.046, 1.460, 0.012), (s * 0.052, 1.420, 0.060), 0.0125), Cone("Trunk", (s * 0.052, 1.420, 0.060), (s * 0.014, 1.330, 0.092), 0.0125, 0.007), Cone("Trunk", (s * 0.046, 1.460, 0.012), (0, 1.466, -0.055), 0.0125)])
    face = FACE | LISTENING | {"wide": 0.92, "long": 0.006, "brow": 0.0095, "cheek": 0.0190, "hollow": 1.3, "nose": 0.75, "nose_x": -0.002, "jaw": 0.88, "chin": 0.0135, "open": 24, "mouth": 0.023, "neck": 0.033, "big_ears": (1.35, 55),
                               "wounds": (((0.031, 1.684, 0.090), (0.0165, 0.0150, 0.030)), ((-0.031, 1.684, 0.090), (0.0165, 0.0150, 0.030)))}
    return {
        "arms": ((0.065, 0), (0.065, 0)), "drops": (0.030, 0.044), "drips": True, "reach": 1.1, "skin": (112, 104, 96), "hair": (70, 60, 50), "hand": (0.90, 0.018, 0.0145), "shoes": (None, None), "shaft": 0.115,
        "looks": {"trousers": ((92, 82, 86), "stripe"), "top": ((92, 82, 86), "stripe"), "shoe": ((0, 0, 0), "leather")},
        "layers": [Layer("skin", flesh, k=0.020), Layer("trousers", trousers, wrinkle=0.009, k=0.012), Layer("top", top + lapels, [Ball("Trunk", (0, 1.450, 0.070), (0.034, 0.075, 0.060))], wrinkle=0.010), Layer("skin", neck, k=0.010)],
        "wounds": Wounds([Ball("Trunk", (-0.080, 1.060, 0.115), (0.050, 0.050, 0.050)), Ball("LeftForeArm", (0.330, 1.030, 0.010), (0.022, 0.050, 0.024))], [Layer("gut", entrails((-0.078, 1.060, 0.092), (0.028, 0.026, 0.008), 7, rng, 0.012), k=0.004)]),
        "face": face,
        "locks": locks(0.006, [([(0.0, 1.76, -0.085), (0.02, 1.690, -0.100), (0.012, 1.625, -0.085)], 0.026), ([(-0.03, 1.75, -0.080), (-0.040, 1.690, -0.090), (-0.034, 1.610, -0.074)], 0.022),
                               ([(0.03, 1.795, 0.02), (0.050, 1.775, 0.050), (0.054, 1.735, 0.066)], 0.012), ([(-0.02, 1.80, 0.02), (-0.030, 1.785, 0.055), (-0.026, 1.750, 0.076)], 0.013)], face),
    }


def gut_weights(v, side):
    """Each point follows the run of gut it lies on, handing over to the next round the joint.
    `crates/zs_core/src/crawl.rs` moves those bones."""
    chain = [NAMES.index("Hips")] + [NAMES.index(side + bone) for bone in GUT_BONES]
    at = (1.0 - v[:, 1]) / 0.15 + 0.5
    low = np.floor(at).astype(int)
    share = np.clip((at - low - 0.25) / 0.5, 0, 1)
    joints, weight = np.zeros((len(v), 4), int), np.zeros((len(v), 4))
    joints[:, 0], joints[:, 1] = (np.take(chain, np.clip(low + n, 0, len(chain) - 1)) for n in (0, 1))
    weight[:, 0], weight[:, 1] = 1 - share, share
    return joints, weight


def rope(side, s, rng, thick, lumps, end, swing, x=0.0):
    """One length of gut down the strand's bones. Its front is what lies on the floor, so that stays
    flat; it winds and swells to the sides and the back. `swing` is how far it winds."""
    y = np.linspace(1.060, end, int((1.060 - end) / 0.021))
    a, b, c = rng.uniform(0, 6, 3)
    r = thick * (1 + lumps * np.sin(y * 118 + a) + 0.16 * np.sin(y * 23 + b)) * np.interp(y, (end, end + 0.05), (0.55, 1))
    across = s * (0.045 + x) + swing * (np.sin(y * 26 + b) + 0.45 * np.sin(y * 57 + c)) * np.clip((1.05 - y) / 0.08, 0, 1)
    points = np.stack([across, y, 0.058 - r - swing * 0.45 * (1 + np.sin(y * 34 + c))], 1)
    return [Cone(side + "UpLeg", p, q, m, n) for p, q, m, n in zip(points, points[1:], r, r[1:])]


def crawler(rng):
    """Torn in two at the waist: a labourer's back and arms, the sleeves ripped off his shirt, his
    spine and guts trailing behind."""
    trunk = [(0.965, 0.128, 0.092, -0.006), (1.030, 0.136, 0.098, -0.004), (1.100, 0.140, 0.100, -0.002), (1.180, 0.146, 0.104, -0.004),
             (1.280, 0.160, 0.116, -0.010), (1.360, 0.166, 0.118, -0.016), (1.430, 0.152, 0.096, -0.020), (1.495, 0.086, 0.066, -0.020)]
    side_drop = lambda s: 0.024 if s == -1 else -HUNCH
    back = [Ball("Trunk", (0, y, -0.103 - 0.022 * np.clip((y - 1.10) / 0.16, 0, 1) + 0.025 * np.clip((y - 1.38) / 0.06, 0, 1)), (0.013, 0.017, 0.017)) for y in np.arange(1.08, 1.46, 0.045)]
    blades = both(lambda side, s: [Cone("Spine2", (s * 0.062, 1.265, -0.108), (s * 0.115, 1.400, -0.098), 0.028, 0.034)])
    pecs = both(lambda side, s: [Ball("Trunk", (s * 0.070, 1.350, 0.066), (0.070, 0.052, 0.040))])
    flesh = [Loft(trunk, ragged=0.055)] + shoulders(0.002, 0.052, -1, 0.024) + blades + pecs + back
    flesh += arm_flesh("Left", 1, (0.070, 0.060, 0.046, 0.058, 0.0265), out=0.026, drop=side_drop(1)) + arm_flesh("Right", -1, (0.066, 0.056, 0.044, 0.054, 0.0255), out=0.024, drop=side_drop(-1))
    shirt = [grown(trunk, [(1.0, 0.016), (1.2, 0.010), (1.5, 0.008)], 1.075, 1.462, ragged=0.09)] + shoulders(0.002, 0.060, -1, 0.024) + [Cone(b.bone, b.a, b.b, b.ra + 0.009, b.rb + 0.009) for b in blades] + [Ball("Trunk", b.c, b.r + 0.009) for b in pecs]
    tears = [Ball("Trunk", (-0.030, 1.185, -0.135), (0.060, 0.150, 0.060)), Ball("Trunk", (0.112, 1.080, 0.090), (0.042, 0.105, 0.080)), Ball("Trunk", (0.070, 1.075, 0.110), (0.040, 0.050, 0.060)), Ball("Trunk", (0, 1.480, 0.070), (0.064, 0.066, 0.060)), Ball("Trunk", (0.140, 1.225, -0.070), (0.055, 0.070, 0.065))]
    hollow = [Ball("Trunk", (0.004, 0.945, -0.002), (0.114, 0.105, 0.080)), Ball("Trunk", (-0.030, 0.970, -0.095), (0.062, 0.085, 0.050)), Ball("Trunk", (0.115, 0.950, 0.050), (0.055, 0.080, 0.060)), Ball("Trunk", (0.128, 1.225, -0.072), (0.040, 0.052, 0.044)),
              Ball("RightArm", (-0.300, 1.330, -0.045), (0.032, 0.056, 0.034)), Ball("LeftForeArm", (0.372, 1.045, 0.014), (0.026, 0.050, 0.028))]
    knobs = [(np.array((0.006 * np.sin(i * 1.3), 1.075 - 0.031 * i, -0.052 - 0.004 * i + 0.0016 * i * i)), 1 - 0.045 * i) for i in range(7)]
    spine = [shape for at, k in knobs for shape in (Ball("Trunk", at, np.array((0.0235, 0.0125, 0.0200)) * k), Cone("Trunk", at + (0, -0.004, -0.012), at + (0, -0.012, -0.040 * k), 0.0085 * k, 0.0060 * k),
                                                    Cone("Trunk", at + (-0.036 * k, 0, -0.012), at + (0.036 * k, 0, -0.012), 0.0060 * k))] + [Cone("Trunk", a[0], b[0], 0.0135) for a, b in zip(knobs, knobs[1:])]
    side_ribs = [Cone("Trunk", a, b, 0.0072) for y in (1.255, 1.225, 1.195) for a, b in zip(*(lambda path: (path, path[1:]))(smooth_path([(0.070, y + 0.012, -0.108), (0.116, y, -0.086), (0.139, y - 0.012, -0.046)], 2)))]
    face = FACE | {"wide": 1.02, "brow": 0.0175, "cheek": 0.0185, "hollow": 1.0, "nose": 1.15, "nose_x": 0.005, "jaw": 1.14, "chin": 0.0185, "open": 19, "mouth": 0.029, "neck": 0.055, "ears": 0.95, "size": 0.98,
                   "wounds": (((-0.044, 1.622, 0.080), (0.034, 0.024, 0.030)), ((0.040, 1.778, -0.034), (0.030, 0.021, 0.046)), ((-0.052, 1.735, 0.060), (0.018, 0.018, 0.022)))}
    return {
        "arms": ((0.064, 0.026), (0.061, 0.024)), "drops": (0, 0.020), "reach": 1.4, "skin": (100, 88, 74), "hair": (32, 27, 23), "hand": (1.32, 0.029, 0.0265, 0.0255), "shoes": (None, None), "shaft": 0.115,
        "looks": {"shirt": ((58, 62, 66), "heavy"), "shoe": ((0, 0, 0), "leather")},
        "layers": [Layer("skin", flesh, k=0.026), Layer("shirt", shirt, tears, wrinkle=0.009), Layer("skin", [Cone("Neck", (0, 1.44, -0.020), (0, 1.53, -0.016), 0.057, 0.052)])],
        "wounds": Wounds(hollow, [Layer("bone", spine + side_ribs, k=0.004),
                                  Layer("gut", entrails((0.020, 1.005, 0.026), (0.070, 0.028, 0.034), 11, rng, 0.019) + [Ball("Trunk", (-0.050, 1.000, 0.020), (0.042, 0.050, 0.036))], k=0.006)]),
        # A thick lumpy one, and a tangle of thin ones.
        "guts": {"Left": rope("Left", 1, rng, 0.0260, 0.20, 0.395, 0.016) + rope("Left", 1, rng, 0.0110, 0.10, 0.640, 0.030),
                 "Right": rope("Right", -1, rng, 0.0170, 0.10, 0.440, 0.026) + rope("Right", -1, rng, 0.0150, 0.12, 0.560, 0.024, 0.012) + rope("Right", -1, rng, 0.0110, 0.10, 0.720, 0.032)},
        "face": face,
        "locks": None,
    }


# --- the berserker ---------------------------------------------------------------------------------
#
# Its muscles are one layer and what is left of its skin lies over them, so a tear in the skin has a
# real edge and shows the muscle it lies on.

BERSERK_GLOW = (1.0, 0.36, 0.08)


class Torn:
    """Another shape with a wandering edge: where skin has torn away."""

    def __init__(self, shape, wander=0.035):
        self.shape, self.bone, self.wander = shape, shape.bone, wander
        self.lo, self.hi = shape.lo - wander / 2, shape.hi + wander / 2

    def sdf(self, p):
        return self.shape.sdf(p) + self.wander * (0.7 * noise(p, 24, 61) + 0.3 * noise(p, 60, 62) - 0.5)


def spindle(bone, a, b, r, ends=(0.45, 0.35), belly=0.42):
    """A muscle: thick in the middle, tendons at both ends."""
    a, b = np.array(a, float), np.array(b, float)
    mid = a + (b - a) * belly
    return [Cone(bone, a, mid, r * ends[0], r), Cone(bone, mid, b, r, r * ends[1])]


class Flayed(Layer):
    """Muscle with the skin still on it, `skin` thick, but where the `gone` shapes tore it off. One closed shape,
    so that skin and flesh cannot come apart in a bend."""

    def __init__(self, look, adds, gone, skin, k):
        super().__init__(look, adds, k=k)
        self.gone, self.skin = gone, skin

    def left(self, p):
        """How far from the edge of the skin, in metres; less than nothing on bare muscle."""
        return np.min([g.sdf(p) for g in self.gone], 0)

    def sdf(self, p):
        d = super().sdf(p)
        at = np.flatnonzero(np.abs(d) < 0.03)
        d[at] -= self.skin * np.clip(self.left(p[at]) / 0.005, 0, 1)
        return d


def berserker_arm(side, s, out):
    arm, elbow, hand = AT[side + "Arm"], AT[side + "ForeArm"], AT[side + "Hand"]
    push = np.array((s * out, 0, 0))
    top, low = arm + push * 0.7 + (0, 0.010, 0), elbow + push * 0.6
    on = lambda a, b, t, x, z: a + (b - a) * t + (s * x, 0, z)
    shapes = [Cone(side + "Arm", top + (0, -0.02, 0), low, 0.044, 0.034), Cone(side + "ForeArm", low, hand, 0.034, 0.024)]
    # Shoulder cap in three heads.
    for x, z, r in ((0.006, 0.042, 0.054), (0.040, -0.002, 0.061), (0.004, -0.046, 0.054)):
        shapes += spindle(side + "Arm", top + (s * x * 0.4, 0.012, z * 0.8), on(top, low, 0.52, x * 0.9, z * 0.35), r, (0.85, 0.35), 0.30)
    shapes += spindle(side + "Arm", on(top, low, 0.22, -0.004, 0.022), on(top, low, 0.98, 0.0, 0.020), 0.053, (0.5, 0.4), 0.52)  # biceps
    shapes += spindle(side + "Arm", on(top, low, 0.18, 0.012, -0.024), on(top, low, 0.98, 0.006, -0.020), 0.056, (0.5, 0.5), 0.48)  # triceps
    # The forearm's bellies, fat below the elbow and strings at the wrist.
    for x, z, r, t in ((0.025, 0.020, 0.046, 0.28), (-0.017, 0.024, 0.040, 0.34), (0.014, -0.029, 0.043, 0.30), (-0.021, -0.013, 0.035, 0.40)):
        shapes += spindle(side + "ForeArm", on(low, hand, -0.02, x * 0.6, z * 0.6), on(low, hand, 0.96, x * 0.45, z * 0.5), r, (0.75, 0.36), t)
    return shapes


def berserker_leg(side, s):
    hip, knee, foot = AT[side + "UpLeg"], AT[side + "Leg"], AT[side + "Foot"]
    on = lambda a, b, t, x, z: a + (b - a) * t + (s * x, 0, z)
    shapes = [Cone(side + "UpLeg", hip + (0, -0.03, -0.004), knee, 0.060, 0.040), Ball(side + "Leg", knee + (0, 0, 0.020), (0.036, 0.042, 0.036)),
              Cone(side + "Leg", knee, foot + (0, 0.01, 0), 0.038, 0.0300)]
    shapes += spindle(side + "UpLeg", on(hip, knee, 0.05, 0.014, 0.026), on(hip, knee, 0.97, 0.020, 0.016), 0.049, (0.7, 0.45), 0.6)
    shapes += spindle(side + "UpLeg", on(hip, knee, 0.10, -0.018, 0.028), on(hip, knee, 1.00, -0.016, 0.018), 0.047, (0.7, 0.6), 0.62)
    shapes += spindle(side + "UpLeg", on(hip, knee, 0.08, 0.004, -0.028), on(hip, knee, 0.99, 0.004, -0.016), 0.043, (0.8, 0.5), 0.42)
    shapes += spindle(side + "Leg", on(knee, foot, 0.04, 0.018, -0.022), on(knee, foot, 0.80, 0.004, -0.018), 0.043, (0.55, 0.40), 0.34)
    shapes += spindle(side + "Leg", on(knee, foot, 0.02, -0.018, -0.020), on(knee, foot, 0.84, -0.004, -0.018), 0.045, (0.55, 0.38), 0.40)
    shapes += spindle(side + "Leg", on(knee, foot, 0.06, 0.014, 0.012), on(knee, foot, 0.90, -0.004, 0.006), 0.026, (0.7, 0.6), 0.35)
    return shapes


def talons(side, s):
    """Fingers that end in hooked claws as long as the fingers."""
    out = []
    for finger, long in (("Index", 0.105), ("Middle", 0.115), ("Ring", 0.108), ("Pinky", 0.088), ("Thumb", 0.075)):
        b, c = AT[f"{side}Hand{finger}2"], AT[f"{side}Hand{finger}3"]
        way = (c - b) / np.linalg.norm(c - b)
        root = c + (c - b) * 0.55
        hook = np.array((-s * 0.10, 0.0, 0.34 if finger != "Thumb" else 0.10))
        path = [root, root + way * long * 0.5 - hook * long * 0.10, root + (way + hook) * long]
        out += [Cone(f"{side}Hand{finger}3", path[0], path[1], 0.0105, 0.0078), Cone(f"{side}Hand{finger}3", path[1], path[2], 0.0078, 0.0026)]
    return out


def toe_claws(side, s):
    ball = AT[side + "ToeBase"]
    return [Cone(side + "ToeBase", ball + (s * x, -0.016, z), ball + (s * x * 1.05, -0.025, z + 0.030), r, 0.003)
            for x, z, r in ((-0.028, 0.086, 0.0100), (-0.005, 0.084, 0.0080), (0.014, 0.074, 0.0076), (0.030, 0.060, 0.0072), (0.045, 0.045, 0.0070))]


def berserker(rng):
    """Skinned alive by its own rage: bare muscle under torn grey skin, hooked claws, burst wrist straps."""
    trunk = [(0.880, 0.112, 0.084, -0.012), (0.955, 0.134, 0.092, -0.010), (1.050, 0.126, 0.082, -0.008), (1.130, 0.126, 0.082, -0.008), (1.220, 0.158, 0.106, -0.012),
             (1.310, 0.190, 0.126, -0.020), (1.390, 0.188, 0.120, -0.028), (1.460, 0.146, 0.092, -0.034), (1.540, 0.070, 0.064, -0.030)]
    meat = both(lambda side, s: [
        Cone("Neck", (s * 0.020, 1.605, -0.034), (s * 0.100, 1.530, -0.027), 0.030, 0.058), Cone(side + "Shoulder", (s * 0.100, 1.530, -0.027), (s * 0.196, 1.480, -0.022), 0.058, 0.056),  # neck to shoulder
        *spindle("Neck", (s * 0.046, 1.622, -0.012), (s * 0.014, 1.446, 0.036), 0.0185, (0.8, 0.8), 0.5),  # the cords of the neck
        *spindle("Trunk", (s * 0.018, 1.392, 0.070), (s * 0.170, 1.424, 0.038), 0.056, (0.7, 0.6), 0.5),  # chest, upper and lower
        *spindle("Trunk", (s * 0.018, 1.335, 0.082), (s * 0.170, 1.385, 0.038), 0.060, (0.75, 0.6), 0.45),
        *spindle("Trunk", (s * 0.040, 1.080, -0.062), (s * 0.164, 1.360, -0.056), 0.068, (0.5, 0.8), 0.72),  # the back's wide wings
        *spindle("Trunk", (s * 0.030, 1.030, -0.070), (s * 0.034, 1.420, -0.112), 0.030, (0.8, 0.8), 0.5),  # beside the spine
        *[Ball("Trunk", (s * 0.030, y, z), (0.029, 0.030, 0.022)) for y, z in ((1.242, 0.082), (1.180, 0.070), (1.118, 0.066), (1.056, 0.068))],  # belly
        *[c for i in range(4) for c in spindle("Trunk", (s * 0.072, 1.262 - 0.044 * i, 0.078 - 0.006 * i), (s * (0.142 - 0.010 * i), 1.300 - 0.040 * i, 0.010), 0.019, (0.5, 0.5))],  # over the ribs
    ])
    meat += both(lambda side, s: berserker_arm(side, s, 0.052) + berserker_leg(side, s))
    meat = [Loft(trunk)] + meat
    arm, elbow, hand = (AT["Right" + n] for n in ("Arm", "ForeArm", "Hand"))
    gone = [Torn(shape) for shape in (
        Cone("RightArm", arm + (-0.02, 0.05, 0), elbow + (-0.03, -0.03, 0), 0.100), Ball("Trunk", (-0.090, 1.370, 0.120), (0.120, 0.090, 0.110)),
        Ball("Trunk", (0.010, 1.170, 0.110), (0.070, 0.115, 0.060)), Ball("Trunk", (-0.020, 1.330, -0.150), (0.095, 0.230, 0.080)),
        Cone("LeftForeArm", AT["LeftForeArm"] + (0.05, -0.03, 0.02), AT["LeftHand"] + (0.0, 0.06, 0.02), 0.050), Ball("LeftArm", (0.265, 1.390, 0.045), (0.060, 0.075, 0.055)),
        Ball("LeftUpLeg", (0.110, 0.660, 0.080), (0.055, 0.110, 0.050)), Ball("RightLeg", (-0.140, 0.390, 0.000), (0.055, 0.125, 0.070)))]
    body = Flayed("skin", meat, gone, 0.005, 0.008)
    trousers = [grown(trunk, 0.010, 0.880, 1.035, ragged=0.01)] + trouser_leg("Left", 1, (0.086, 0.085, 0.080), 0.700, 0.08) + trouser_leg("Right", -1, (0.086, 0.076, 0.068), 0.440, 0.07)
    along = lambda side, t, out: AT[side + "ForeArm"] + (AT[side + "Hand"] - AT[side + "ForeArm"]) * t + (out, 0, 0)
    straps = both(lambda side, s: [Sleeve(side + "ForeArm", along(side, 0.66, 0), along(side, 0.92, 0), 0.044, 0.041), Ball(side + "ForeArm", along(side, 0.78, s * 0.040), (0.010, 0.017, 0.015))])
    ridge = lambda y: -0.108 - 0.036 * np.sin((1.54 - y) * 6.0)
    spine = [Cone("Trunk", (0, y + 0.014, ridge(y) + 0.006), (0, y - 0.022, ridge(y) - 0.034), 0.0195, 0.0070) for y in np.linspace(1.500, 1.070, 7)]
    spine += [Cone("Trunk", (0, a, ridge(a) + 0.004), (0, b, ridge(b) + 0.004), 0.013) for a, b in zip(np.linspace(1.500, 1.070, 7), np.linspace(1.500, 1.070, 7)[1:])]
    lip = swing_jaw((0, 1.6085, 0.093), 21)
    face = FACE | {"wide": 0.98, "long": 0.006, "brow": 0.0180, "cheek": 0.0210, "hollow": 1.0, "nose": 0.55, "jaw": 1.12, "chin": 0.0185, "open": 21, "mouth": 0.036, "neck": 0.056, "ears": 0.55, "size": 0.98,
                   "at": (0, -0.008, 0.020), "teeth": (2.1, 4), "wounds": (((0, 1.6235, 0.099), (0.036, 0.0085, 0.013)), (lip, (0.034, 0.0085, 0.012)), ((-0.034, 1.782, 0.020), (0.046, 0.032, 0.054)))}

    def paint(c, p, tag, look, seed):
        """Fibres that run the way each muscle pulls, pale where it turns to tendon."""
        mid = noise(p, 40, seed + 50)
        edge = body.left(p)
        skin_at = (tag == LAYER_TAG) & (look == "skin") & (edge > 0.001)
        vein = 1 - np.abs(noise(p + (mid[:, None] - 0.5) * 0.03, 26, seed + 55) - 0.5) * 26
        c = blend(c, (30, 22, 27), np.clip(vein, 0, 1) * 0.65 * np.clip((noise(p, 9, seed + 56) - 0.40) * 5, 0, 1) * (skin_at | (tag == SKIN_TAG)))
        c = blend(c, (34, 9, 8), np.clip(1 - edge / (0.010 + 0.020 * mid), 0, 1) * skin_at)
        c = blend(c, (33, 12, 11), np.clip((noise(p * (1, 0.4, 1), 16, seed + 57) - 0.50) * 4, 0, 0.85) * (look == "trousers"))
        # The lower half of its face has no skin left, nor its right cheek up to the split scalp.
        h = (p - HEAD_AT - face["at"]) / face["size"] + HEAD_AT
        low = 1.648 + 0.30 * np.abs(h[:, 0]) + 0.030 * (noise(p, 45, seed + 58) - 0.5) + 0.125 * np.clip((-h[:, 0] - 0.016 + 0.045 * (noise(p, 38, seed + 61) - 0.5)) / 0.018, 0, 1) - 0.20 * np.clip((0.030 - h[:, 2]) / 0.05, 0, 1)
        bare = np.clip((low - h[:, 1]) / 0.004, 0, 1) * np.clip((h[:, 1] - 1.530) / 0.02, 0, 1) * (tag == SKIN_TAG) * (np.abs(p[:, 0]) < 0.12)
        strings = noise(np.stack([np.arctan2(h[:, 0], h[:, 2] + 0.03) * 0.10 + 0.12 * h[:, 1], h[:, 1] * 0.10, 0 * h[:, 0]], 1), 260, seed + 59)
        raw = blend(np.array((52, 17, 15)) * (0.35 + 1.0 * strings)[:, None], (80, 65, 52), np.clip((noise(p, 30, seed + 60) - 0.55) * 5, 0, 0.8) * (0.4 + 0.6 * strings))
        c = blend(c, raw, bare)
        c = blend(c, (22, 8, 8), np.clip(1 - np.abs(low - h[:, 1]) / 0.006, 0, 0.8) * (tag == SKIN_TAG) * (np.abs(p[:, 0]) < 0.12))
        m = np.flatnonzero((tag == LAYER_TAG) & (look == "skin") & (edge <= 0.001))
        q, best, fibre, end = p[m], np.full(len(m), 9.0), np.zeros(len(m)), np.zeros(len(m))
        for shape in meat[1:]:
            d = shape.sdf(q)
            near = np.flatnonzero(d < best)
            best[near] = d[near]
            if isinstance(shape, Cone):
                way = shape.b - shape.a
                t = np.clip((q[near] - shape.a) @ way / (way @ way), 0, 1)
                off = q[near] - shape.a - t[:, None] * way
                fibre[near] = noise(off * 230 + (t * np.linalg.norm(way) * 9)[:, None], 1.0, seed + 51)
                end[near] = np.where(shape.rb < shape.ra, t, 1 - t) if min(shape.ra, shape.rb) < 0.62 * max(shape.ra, shape.rb) else 0
            else:
                fibre[near] = noise(q[near] * (1, 0.2, 1), 230, seed + 51)
                end[near] = 0
        flesh = np.array((58, 17, 16)) * (0.55 + 0.85 * fibre)[:, None]
        flesh = blend(flesh, (84, 66, 53), np.clip((end - 0.62) * 2.4, 0, 0.75) * (0.5 + 0.6 * fibre))
        flesh = blend(flesh, (28, 9, 10), (noise(q, 12, seed + 52) - 0.50) * 2.4)  # dried black
        c[m] = blend(flesh, (64, 46, 40), (noise(q, 21, seed + 53) - 0.66) * 3)  # rags of skin still on it
        claw = (tag == SKIN_TAG) & (((np.abs(p[:, 0]) > 0.27) & (p[:, 1] < 0.748)) | ((np.abs(p[:, 0]) > 0.27) & (p[:, 2] > 0.055) & (p[:, 1] < 0.80)) | ((p[:, 1] < 0.05) & (p[:, 2] > 0.182)))
        horn = np.array((44, 36, 27)) * (0.6 + 0.8 * noise(p * (1, 0.15, 1), 120, seed + 54))[:, None]
        c = np.where(claw[:, None], blend(horn, (52, 10, 9), (mid - 0.45) * 2.5), c)
        return c

    return {
        "arms": ((0.084, 0.052), (0.084, 0.052)), "skin": (57, 53, 48), "eyes": (214, 84, 22), "hair": (24, 20, 19), "hand": (1.45, 0.006, 0.0265), "shoes": (None, None), "shaft": 0.115, "bare": 1.12, "reach": 1.3,
        "talons": talons, "toe_claws": toe_claws, "paint": paint, "drips": True,
        "looks": {"trousers": ((27, 27, 29), "work"), "strap": ((34, 25, 19), "leather")},
        "layers": [body, Layer("bone", spine, k=0.004), Layer("trousers", trousers, wrinkle=0.008, k=0.012), Layer("strap", straps, k=0.006),
                   Layer("skin", [Cone("Neck", (0, 1.49, -0.028), (0, 1.58, -0.012), 0.062, 0.054)])],
        "wounds": Wounds([Ball("Trunk", (0.098, 1.238, 0.082), (0.050, 0.056, 0.050))], [Layer("bone", ribs(1, (1.262, 1.234, 1.206), 0.128, 0.076, 0.0078), k=0.004)]),
        "face": face,
        "locks": None,
    }


def screamer(rng):
    """A starved woman in a long nightgown, her jaw hanging wide on a stretched neck, hair wild round her face."""
    # Her seat is small: it must stay inside the gown when she kneels.
    trunk = [(0.900, 0.092, 0.062, -0.006), (0.955, 0.122, 0.078, -0.010)] + [(y, wide - 0.026, deep - 0.020, z) for y, wide, deep, z in WOMAN[2:]]
    drop = lambda s: 0.030 if s == -1 else 0.012
    sunk = lambda r: both(lambda side, s: [Cone(side + "Shoulder", (s * 0.032, 1.460, -0.022), (s * 0.160, 1.440 - drop(s), -0.014), r, r)])
    bones = both(lambda side, s: [Cone("Spine2", (s * 0.014, 1.412, 0.040), (s * 0.050, 1.418, 0.030), 0.0080, 0.0060)])
    cords = both(lambda side, s: [Cone("Neck", (s * 0.010, 1.425, 0.026), (s * 0.026, 1.560, 0.004), 0.0070, 0.0080)])
    flesh = [Loft(trunk)] + sunk(0.027) + bones + chest(0.032, 1.300, z=0.054) + both(lambda side, s: arm_flesh(side, s, (0.034, 0.0265, 0.0245, 0.0250, 0.0140), drop=drop(s)) + leg_flesh(side, s, (0.050, 0.033, 0.031, 0.0250)))
    gown = [grown(trunk, [(1.0, 0.006), (1.1, 0.020), (1.25, 0.016), (1.5, 0.008)], 1.000, 1.434)] + sunk(0.036) + chest(0.042, 1.300, z=0.054)
    gown += both(lambda side, s: sleeve(side, s, (0.063, 0.053, 0.045, 0.050), 1.05, drop=drop(s)))
    # Wide from the elbow down, clear of the ribs: it hangs out and back.
    gown += [Sleeve(side + "ForeArm", AT[side + "ForeArm"], AT[side + "ForeArm"] + (AT[side + "Hand"] - AT[side + "ForeArm"]) * end + (s * 0.034, 0, -0.022), 0.044, wide, 0.06) for side, s, end, wide in (("Left", 1, 0.80, 0.082), ("Right", -1, 0.42, 0.066))]
    slip = [grown(trunk, 0.004, 0.895, 1.010)]
    ring = lambda a: np.array((np.sin(a) * 0.074, 1.448 - 0.034 * np.cos(a), -0.012 + np.cos(a) * 0.064))
    frill = [Cone("Spine2", ring(a), ring(a + np.pi / 7), 0.0115) for a in np.arange(14) * np.pi / 7]
    face = FACE | {"wide": 0.94, "long": -0.006, "brow": 0.0095, "cheek": 0.0200, "hollow": 1.4, "nose": 0.75, "jaw": 1.00, "chin": 0.0135, "open": 4, "drop": 0.028, "push": 0.002, "mouth": 0.031, "neck": 0.031, "ears": 0.7, "size": 0.96, "at": (0, 0.030, 0.004),
                   "wounds": (((0.040, 1.616, 0.068), (0.015, 0.024, 0.030)), ((-0.040, 1.616, 0.068), (0.015, 0.024, 0.030)))}
    return {
        "arms": ((0.060, 0), (0.060, 0)), "drops": (0.010, 0.026), "drips": True, "reach": 1.2, "skin": (110, 102, 94), "hair": (40, 34, 31), "hand": (0.88, 0.022, 0.0140), "shoes": (None, None), "shaft": 0.115, "bare": 0.88, "loose": True, "run": True,
        "looks": {"slip": ((86, 80, 70), "plain"), "gown": ((98, 91, 79), "linen"), "shoe": ((0, 0, 0), "leather")},
        "layers": [Layer("skin", flesh, k=0.018), Layer("slip", slip), Layer("gown", gown, [Ball("Trunk", (0, 1.462, 0.052), (0.074, 0.048, 0.060)), Ball("Trunk", (0.074, 1.215, 0.080), (0.028, 0.056, 0.050)), Ball("Trunk", (0.088, 1.165, 0.070), (0.024, 0.040, 0.050))], wrinkle=0.007), Layer("gown", frill, k=0.004),
                   Layer("skin", [Cone("Neck", (0, 1.41, -0.018), (0, 1.54, -0.012), 0.028)] + cords, k=0.008)],
        "wounds": Wounds([Ball("RightForeArm", (-0.300, 1.075, -0.004), (0.022, 0.050, 0.026)), Ball("Trunk", (0.076, 1.205, 0.056), (0.020, 0.040, 0.020))], []),
        "drape": ("gown", dict(rings=[(1.100, 0.114, 0.088, -0.004), (1.000, 0.166, 0.142, -0.022), (0.880, 0.190, 0.176, -0.024), (0.720, 0.206, 0.184, -0.014), (0.580, 0.218, 0.190, -0.006), (0.460, 0.228, 0.194, -0.010), (0.340, 0.240, 0.200, -0.016)],
                               around=20, thick=0.022, ragged=0.030, tears=((0.5, 0.10, 0.30), (2.7, 0.07, 0.26), (4.6, 0.09, 0.26)), flutes=0.050, shins=0.60, between=0.18, spread=0.30, seat=0.22)),
        "face": face,
        "locks": locks(0.013, [([(0.03, 1.80, 0.01), (0.086, 1.74, 0.034), (0.093, 1.660, 0.040), (0.094, 1.592, 0.046)], 0.027), ([(-0.03, 1.80, 0.01), (-0.084, 1.74, 0.038), (-0.090, 1.655, 0.044), (-0.091, 1.578, 0.048)], 0.027),
                               ([(0.05, 1.79, -0.02), (0.094, 1.71, -0.012), (0.106, 1.600, -0.010), (0.112, 1.540, -0.008)], 0.032), ([(-0.05, 1.79, -0.02), (-0.094, 1.71, -0.012), (-0.106, 1.600, -0.006), (-0.114, 1.515, 0.000)], 0.032),
                               ([(0.05, 1.77, -0.05), (0.084, 1.68, -0.062), (0.092, 1.570, -0.078), (0.108, 1.465, -0.092)], 0.038), ([(-0.05, 1.77, -0.05), (-0.084, 1.68, -0.062), (-0.092, 1.570, -0.074), (-0.104, 1.430, -0.090)], 0.038),
                               ([(0.02, 1.78, -0.08), (0.028, 1.66, -0.104), (0.032, 1.440, -0.126)], 0.046), ([(-0.03, 1.76, -0.08), (-0.032, 1.63, -0.106), (-0.036, 1.480, -0.124)], 0.044),
                               ([(-0.02, 1.80, 0.03), (0.016, 1.785, 0.068), (0.030, 1.720, 0.088), (0.034, 1.665, 0.092)], 0.013), ([(-0.03, 1.79, 0.03), (-0.050, 1.755, 0.064), (-0.060, 1.690, 0.078), (-0.060, 1.620, 0.084)], 0.013)], face, 0.026),
    }



# Hard things that go with one bone, a helmet and its visor: this tag and the ones after it.
GEAR_TAG = 40


def on_skin(flesh, k, centre, way):
    """Where a line from `centre` leaves the flesh."""
    line = np.array(centre, float) + np.linspace(0, 0.6, 1200)[:, None] * (np.array(way, float) / np.linalg.norm(way))
    return line[np.argmax(Layer("skin", flesh, k=k).sdf(line) > 0)]


def bloater(rng):
    """Blown up with rot: an apron of belly over the trousers, a neck as wide as the head, boils, the shirt burst open."""
    trunk = [(0.840, 0.172, 0.136, -0.012), (0.940, 0.196, 0.150, -0.012), (1.050, 0.200, 0.146, -0.012), (1.160, 0.194, 0.138, -0.012), (1.270, 0.184, 0.130, -0.014),
             (1.360, 0.176, 0.124, -0.020), (1.430, 0.158, 0.108, -0.026), (1.500, 0.112, 0.090, -0.026), (1.560, 0.086, 0.080, -0.016)]
    hanging = [(0.808, 0.130, 0.080, 0.228), (0.832, 0.200, 0.146, 0.206), (0.885, 0.252, 0.212, 0.190), (0.955, 0.274, 0.252, 0.180), (1.040, 0.268, 0.256, 0.162),
               (1.140, 0.238, 0.226, 0.114), (1.240, 0.194, 0.176, 0.064), (1.330, 0.146, 0.122, 0.014)]
    out, k = 0.060, 0.034
    slope = lambda more: both(lambda side, s: [Cone(side + "Shoulder", (s * 0.055, 1.525, -0.030), (s * 0.172, 1.440, -0.020), 0.054 + more, 0.056 + more)])
    breasts = both(lambda side, s: [Ball("Spine2", (s * 0.092, 1.315, 0.078), (0.092, 0.084, 0.056))])
    flesh = [Loft(trunk), Loft(hanging, bone="Spine")] + slope(0) + breasts
    flesh += arm_flesh("Left", 1, (0.070, 0.070, 0.053, 0.060, 0.036), out=out) + arm_flesh("Right", -1, (0.070, 0.073, 0.056, 0.066, 0.038), out=out)
    flesh += both(lambda side, s: leg_flesh(side, s, (0.120, 0.074, 0.068, 0.042)))
    flesh += [Cone("Neck", (-0.045, 1.530, -0.066), (0.045, 1.530, -0.066), 0.036), Ball("Spine2", (0, 1.478, 0.034), (0.112, 0.060, 0.066))]
    nape = Cone("Neck", (0, 1.48, -0.024), (0, 1.56, -0.008), 0.084, 0.072)
    boils = []
    for way, r in (((0.42, 0.42, 1), 0.021), ((0.52, 0.36, 1), 0.012), ((0.44, 0.56, 1), 0.010), ((-0.52, -0.02, 1), 0.024), ((-0.66, 0.05, 1), 0.014), ((-0.50, -0.16, 1), 0.011),
                   ((-0.16, 0.74, 1), 0.015), ((0.60, 0.02, 1), 0.016), ((0.70, -0.10, 1), 0.010)):
        boils.append(Ball("Spine", on_skin(flesh, k, (0, 1.020, 0.100), way), r))
    boils += [Ball("Neck", on_skin(flesh, k, (0, 1.550, 0), (-0.9, -0.3, 0.6)), 0.015), Ball("LeftForeArm", on_skin(flesh, k, (0.355, 1.08, -0.010), (0.7, 0, 0.9)), 0.017),
              Ball("RightForeArm", on_skin(flesh, k, (-0.345, 1.10, -0.012), (-0.6, 0.1, 1)), 0.018), Ball("RightForeArm", on_skin(flesh, k, (-0.345, 1.06, -0.012), (-0.9, 0, 0.6)), 0.015),
              Ball("LeftLeg", on_skin(flesh, k, (0.107, 0.36, -0.01), (0.7, 0, 1)), 0.015)]
    trousers = [grown(trunk, 0.012, 0.850, 1.010)] + both(lambda side, s: trouser_leg(side, s, (0.132, 0.100, 0.102), 0.46 if s == 1 else 0.38, 0.06))
    shirt = [grown(trunk, [(0.90, 0.026), (1.1, 0.014), (1.5, 0.012)], 0.935, 1.490, ragged=0.05), grown(hanging, 0.013, 0.935, 1.330, bone="Spine", ragged=0.05)] + slope(0.012)
    shirt += [Ball("Spine2", b.c, b.r + 0.012) for b in breasts]

    def short_sleeve(side, s, end):  # follows the sag of the arm, which `sleeve` cuts across
        arm, elbow, push = AT[side + "Arm"], AT[side + "ForeArm"], np.array((s * out, 0, 0))
        mid = arm + (elbow - arm) * 0.45 + push + (0, 0, 0.004)
        return [Ball(side + "Arm", arm + push * 0.5 + (s * 0.003, -0.020, 0), (0.082, 0.092, 0.086)), Cone(side + "Arm", arm + push * 0.5 + (0, -0.02, 0), mid, 0.076, 0.089),
                Sleeve(side + "Arm", mid, mid + (elbow + push * 0.5 - mid) * end, 0.089, 0.096, 0.025)]

    shirt += short_sleeve("Left", 1, 0.42) + short_sleeve("Right", -1, 0.62)
    shirt.append(Shell("Trunk", [Loft(trunk), nape, flesh[-2]] + slope(0), k, 0.016, (-0.150, 1.400, -0.300), (0.150, 1.556, -0.020)))  # up the back of the neck
    holes = [Ball("Trunk", (x, y, -0.16), (w, h, 0.06)) for x, y, w, h in ((-0.095, 1.372, 0.034, 0.030), (-0.112, 1.336, 0.022, 0.046), (-0.070, 1.346, 0.040, 0.016), (-0.086, 1.300, 0.012, 0.036), (-0.128, 1.385, 0.026, 0.010))]
    split = on_skin(flesh, k, (0, 1.020, 0.100), (0.20, -0.20, 1))
    tear = Turned(Ball("Spine", split, (0.088, 0.027, 0.040)), split, 24, 2)
    tear.c, tear.r = split, np.array((0.045, 0.027, 0.040))  # the painter asks where a wound is
    face = FACE | {"wide": 1.12, "long": -0.006, "brow": 0.0145, "cheek": 0.0215, "hollow": -0.6, "nose": 1.15, "nose_x": 0.003, "jaw": 1.10, "chin": 0.0180, "open": 13, "mouth": 0.030, "neck": 0.080, "ears": 0.8, "size": 0.97, "at": (0, 0, 0.010),
                   "more": both(lambda side, s: [Ball("Jaw", (s * 0.046, 1.613, 0.040), (0.036, 0.048, 0.050))]) + [Ball("Neck", (0, 1.557, 0.042), (0.074, 0.034, 0.056)), Ball("Neck", (0, 1.512, 0.038), (0.074, 0.034, 0.048))],
                   "wounds": (((0.058, 1.660, 0.064), (0.017, 0.022, 0.022)),)}
    return {
        "arms": ((0.080, out), (0.080, out)), "turn": 0.35, "reach": 2.0, "bands": ((0.55, 0.87),), "bare": 1.35, "skin": (91, 87, 70), "hair": (40, 35, 27), "hand": (1.75, 0.008, 0.036, 0.038), "shoes": (None, None), "shaft": 0.13,
        "looks": {"trousers": ((50, 44, 38), "work"), "shirt": ((50, 54, 58), "heavy"), "shoe": ((0, 0, 0), "leather")},
        "layers": [Layer("skin", flesh + boils, [Ball("Spine", on_skin(flesh, k, (0, 1.020, 0.100), (0, 0.10, 1)), (0.013, 0.010, 0.016))], k=k), Layer("trousers", trousers, wrinkle=0.010, k=0.014),
                   Layer("shirt", shirt, [Opening(0.92, 0.215, 1.42, 0.050, -0.02), Ball("Trunk", (0, 1.500, 0.070), (0.080, 0.080, 0.080)), *holes], wrinkle=0.010, k=0.022),
                   Layer("skin", [nape])],
        "wounds": Wounds([tear], [Layer("gut", [Turned(c, split, 24, 2) for c in entrails(split + (0, 0.045, -0.026), (0.060, 0.007, 0.008), 9, rng, 0.0165)], k=0.004)]),
        "face": face, "belly": boils,
        "locks": locks(0.006, [([(0.03, 1.80, 0.01), (0.062, 1.775, 0.040), (0.072, 1.735, 0.052)], 0.013), ([(-0.02, 1.80, 0.02), (0.012, 1.795, 0.055), (0.030, 1.765, 0.074)], 0.013),
                               ([(-0.04, 1.77, -0.03), (-0.080, 1.73, -0.010), (-0.084, 1.680, -0.014)], 0.015), ([(0.0, 1.73, -0.085), (0.01, 1.66, -0.090), (0.0, 1.605, -0.080)], 0.024)], face),
    }


def paint_belly(p, c, skin, body, seed):
    """Skin stretched thin: black blood pooled low in it, veins, splits, and boils with a yellow head."""
    mid = noise(p, 45, seed + 40)
    front = np.clip(1.25 - np.linalg.norm((p - (0, 1.02, 0.13)) / (0.28, 0.26, 0.32), axis=1), 0, 0.25) * 4 * skin
    c = blend(c, (118, 108, 78), front * 0.35)
    c = blend(c, (56, 42, 52), front * np.clip((0.97 - p[:, 1]) / 0.16 + (mid - 0.5) * 1.2, 0, 1) * 0.70)
    vein = 1 - np.abs(noise(p + (mid[:, None] - 0.5) * 0.03, 21, seed + 41) - 0.5) * 24
    c = blend(c, (48, 34, 52), front * np.clip(vein, 0, 1) * 0.65)
    mark = np.clip(1 - np.abs(noise(p * (2.0, 0.35, 1.0), 26, seed + 42) - 0.5) * 22, 0, 1)
    c = blend(c, (74, 26, 28), front * mark * np.clip((1.10 - p[:, 1]) / 0.10, 0, 1) * 0.6)
    for boil in body["belly"]:
        d = np.linalg.norm(p - boil.c, axis=1) / (boil.r[0] + 0.004)
        c = blend(c, (70, 32, 30), np.clip((1.9 - d) * 0.9, 0, 0.6) * skin)
        c = blend(c, (114, 100, 62), np.clip((1.0 - d) * 3.0, 0, 0.9) * skin)
    return c


class Pane:
    """A curved sheet `thick` either side of the ellipsoid `ball`, its front cut to the outline `edge`, (x, y) points in turn."""

    def __init__(self, ball, thick, edge, back):
        self.ball, self.bone, self.thick, self.edge, self.back = ball, ball.bone, thick, np.array(edge, float), back
        self.lo, self.hi = np.array((*self.edge.min(0), back)), np.array((*self.edge.max(0), ball.hi[2] + 0.02))

    def sdf(self, p):
        q, away, inside = p[:, :2], np.full(len(p), 9.0), np.zeros(len(p), bool)
        for a, b in zip(self.edge, np.roll(self.edge, -1, 0)):
            t = np.clip((q - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1)
            away = np.minimum(away, np.linalg.norm(q - a - t[:, None] * (b - a), axis=1))
            if a[1] != b[1]:
                inside ^= ((a[1] > q[:, 1]) != (b[1] > q[:, 1])) & (q[:, 0] < a[0] + (q[:, 1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]))
        return np.maximum(np.maximum(np.abs(self.ball.sdf(p)) - self.thick, np.where(inside, -away, away)), self.back - p[:, 2])


def split_long(v, f, most, bands, longest=0.046):
    """Halves the longest edges in the height `bands` until none is over `longest` or there are `most` triangles.
    Smooth trousers come out in triangles as long as a hand, and the turn of a hip then falls in one of them."""
    v, f = v.copy(), f.copy()
    while len(f) + 2 <= most:
        edges = np.sort(f[:, [[0, 1], [1, 2], [2, 0]]], 2)
        size = np.linalg.norm(v[edges[:, :, 0]] - v[edges[:, :, 1]], axis=2)
        mid = v[edges].mean(2)[:, :, 1]
        size[~np.any([(mid > low) & (mid < high) for low, high in bands], 0)] = 0
        if size.max() <= longest:
            break
        a, b = edges[np.unravel_index(size.argmax(), size.shape)]
        pair = np.flatnonzero((f == a).any(1) & (f == b).any(1))
        old, new = f[pair], len(v)
        v = np.vstack([v, (v[a] + v[b]) / 2])
        f[pair] = np.where(old == a, new, old)
        f = np.vstack([f, np.where(old == b, new, old)])
    return v, f


# Where the riot zombie's visor was struck, seen from the front.
STRUCK = (0.018, 1.672)


def riot(rng):
    """A policeman in what was left of his armour: closed helmet with half its visor gone, vest, plates, belt; arms and legs without any."""
    trunk = [(y, wide + 0.004, deep + 0.004, z) for y, wide, deep, z in MAN]
    body, out = [Loft(trunk)], 0.034
    arms = dict(out=out)
    flesh = body + shoulders(0.0, 0.042, 1, 0.0) + both(lambda side, s: arm_flesh(side, s, (0.054, 0.049, 0.039, 0.045, 0.0205), **arms) + leg_flesh(side, s, (0.076, 0.050, 0.050, 0.030)))
    trousers = [grown(trunk, 0.010, 0.880, 1.06), Ball("Trunk", (0, 0.862, -0.006), (0.075, 0.055, 0.085))] + trouser_leg("Left", 1, (0.096, 0.078, 0.074), 0.150, 0.0) + trouser_leg("Right", -1, (0.096, 0.080, 0.090), 0.44, 0.06)
    shirt = [grown(trunk, 0.012, 1.000, 1.480)] + shoulders(0.0, 0.052, 1, 0.0) + sleeve("Left", 1, (0.076, 0.070, 0.062, 0.080), 0.86, ragged=0.04, **arms) + sleeve("Right", -1, (0.074, 0.070, 0.062, 0.070), 0.52, ragged=0.05, **arms)
    vest = [grown(trunk, [(0.94, 0.036), (1.05, 0.038), (1.25, 0.036), (1.5, 0.026)], 0.945, 1.470)] + [Strap(body + shoulders(0.0, 0.052, 1, 0.0), 0.022, *sorted((s * 0.055, s * 0.142)), 1.36, 0.026) for s in (1, -1)]
    collar = Layer("vest", [Loft([(1.450, 0.108, 0.098, -0.016), (1.490, 0.100, 0.102, -0.016), (1.546, 0.105, 0.111, -0.018)], bone="Spine2")],
                   [Loft([(1.492, 0.066, 0.070, -0.016), (1.560, 0.088, 0.096, -0.018)], bone="Spine2")], k=0.012)
    slab = lambda thick, lo, hi, tilt=0.0: Shell("Trunk", body, 0.02, thick, lo, hi, tilt)
    plates = [slab(0.068, (-0.128, 1.215, 0.02), (0.128, 1.425, 0.3)), slab(0.066, (-0.132, 1.150, -0.3), (0.132, 1.430, -0.02))]
    pouches = [slab(0.086, (x, 1.078, 0.02), (x + width, 1.176, 0.3)) for x, width in ((-0.130, 0.088), (0.012, 0.118))] + [slab(0.100, (0.066, 1.310, 0.02), (0.110, 1.408, 0.3))]
    straps = [grown(trunk, 0.047, 1.196, 1.230)] + [slab(0.076, (x, 1.360, -0.3), (x + 0.040, 1.470, 0.3)) for x in (-0.112, 0.072)]
    belt = [grown(trunk, 0.050, 0.968, 1.016), slab(0.082, (0.095, 0.925, -0.075), (0.3, 1.022, 0.045)), slab(0.074, (-0.3, 0.935, -0.02), (-0.095, 1.022, 0.055)), slab(0.064, (-0.032, 0.962, 0.02), (0.032, 1.022, 0.3))]
    guard = [Between(Cone("Head", (0, 1.720, -0.024), (0, 1.560, -0.030), 0.121, 0.126), low=1.562)]  # down over the neck
    helmet = Layer("helmet", [Ball("Head", (0, 1.738, -0.012), (0.126, 0.138, 0.148))] + guard + both(lambda side, s: [Ball("Head", (s * 0.126, 1.728, 0.036), (0.017, 0.030, 0.030))]),
                   [Ball("Head", (0, 1.706, -0.008), (0.078, 0.108, 0.098)), Cone("Head", (0, 1.660, -0.018), (0, 1.560, -0.018), 0.090, 0.096), Block("Head", (0, 1.655, 0.130), (0.090, 0.098, 0.130))], k=0.014)
    pane = Pane(Ball("Head", (0, 1.690, -0.005), (0.140, 0.300, 0.166)), 0.0060,
                [(-0.16, 1.776), (0.16, 1.776), (0.16, 1.728), (0.084, 1.722), (0.050, 1.730), (0.008, 1.698), (0.018, 1.664), (-0.010, 1.644), (0.000, 1.616), (-0.026, 1.602), (-0.022, 1.574), (-0.16, 1.574)], 0.030)
    return {
        "arms": ((0.066, out), (0.066, out)), "skin": (100, 94, 82), "hair": (34, 30, 27), "hand": (1.10, 0.006, 0.0205), "shoes": (1.08, 1.08), "shaft": 0.20, "turn": 0.35, "reach": 1.4, "bands": ((0.60, 0.92), (1.20, 1.36)), "skull": 950,
        "looks": {"trousers": ((36, 40, 48), "work"), "shirt": ((40, 45, 54), "heavy"), "vest": ((27, 29, 33), "vest"), "plate": ((54, 57, 55), "vest"), "strap": ((22, 22, 22), "plain"), "belt": ((26, 24, 23), "leather"),
                  "shoe": ((27, 26, 25), "leather"), "helmet": ((40, 43, 46), "helmet"), "glass": ((34, 42, 47), "glass")},
        "layers": [Layer("skin", flesh, k=0.022), Layer("trousers", trousers, wrinkle=0.010, k=0.012), Layer("shirt", shirt, wrinkle=0.008),
                   Layer("vest", vest, [Ball("Trunk", (s * 0.226, 1.405, -0.010), (0.072, 0.112, 0.100)) for s in (1, -1)], k=0.012), collar,
                   Layer("plate", plates + pouches, k=0.008), Layer("strap", straps, k=0.006), Layer("belt", belt, k=0.008)],
        "wounds": Wounds([Ball("RightArm", (-0.262, 1.225, 0.040), (0.034, 0.052, 0.036)), Ball("RightLeg", (-0.130, 0.330, 0.040), (0.030, 0.056, 0.034)), Ball("LeftForeArm", (0.350, 1.080, 0.020), (0.026, 0.050, 0.028))],
                         [Layer("bone", [Cone("RightLeg", (-0.122, 0.395, 0.022), (-0.122, 0.265, 0.022), 0.011)], k=0.004)]),
        "face": FACE | {"wide": 1.0, "brow": 0.0150, "cheek": 0.0180, "hollow": 0.9, "nose": 1.1, "jaw": 1.06, "chin": 0.0175, "open": 12, "mouth": 0.027, "neck": 0.052, "ears": 0.6, "wounds": (((0.048, 1.640, 0.070), (0.022, 0.020, 0.026)),)},
        "gear": [("helmet", helmet, 760, "Head"), ("glass", Layer("glass", [pane], k=0.003), 200, "Head")], "locks": None,
    }


def paint_gear(p, c, kind, seed):
    """Armour: scratches, a dull band round the vest, cracked glass."""
    x, y, z = p.T
    scratch = np.clip(1 - np.abs(noise(p * (1, 1.8, 0.7), 30, seed + 43) - 0.5) * 45, 0, 1) * (noise(p, 12, seed + 44) > 0.52)
    c = blend(c, (92, 92, 88), scratch * (0.45 if kind == "helmet" else 0.12))
    if kind == "vest":
        c = blend(c, (104, 104, 94), 0.85 * (np.abs(y - 1.268) < 0.017) * (noise(p, 34, seed + 45) > 0.30))
    elif kind == "glass":
        dx, dy = x - STRUCK[0], y - STRUCK[1]
        far, angle = np.hypot(dx, dy), np.arctan2(dy, dx) + 0.05 * np.sin(np.hypot(dx, dy) * 90)
        ray = np.abs((angle * 9 / (2 * np.pi)) % 1 - 0.5) * 2 * np.pi / 9 * far
        ring = np.abs(far + 0.007 * np.sin(angle * 5) - 0.066)
        c = blend(c, (104, 112, 112), 0.8 * np.clip(1.6 - ray / 0.0016, 0, 1) + 0.6 * np.clip(1.5 - ring / 0.0016, 0, 1) * (np.sin(angle * 4) > 0))
        c = blend(c, (74, 86, 92), 0.40 * np.clip(1.4 - np.abs(x + 0.6 * y - 0.955) / 0.020, 0, 1))
    return c


# Their files. Kept after ZOMBIES' own: a zombie's place in the list is its seed.
PEOPLE = {f"zombie_{make.__name__}": make for make in (walker_male_a, walker_male_b, walker_female_a, walker_female_b, brute_male, brute_female,
                                                       sprinter_male, sprinter_female, limper_male, limper_female, listener_male, listener_female,
                                                       crawler, screamer, bloater, riot, berserker)}
ZOMBIES |= PEOPLE


# --- people: painting -----------------------------------------------------------------------------


def paint_skin(p, skin, seed):
    broad, mid, fine = noise(p, 9, seed), noise(p, 38, seed + 1), noise(p, 150, seed + 2)
    c = np.tile(np.array(skin, float), (len(p), 1))
    c *= (0.80 + 0.40 * broad)[:, None]
    c = blend(c, (66, 52, 62), (noise(p, 7, seed + 3) - 0.52) * 1.3)  # bruised
    c = blend(c, (68, 70, 54), (noise(p, 6, seed + 4) - 0.55) * 1.2)  # rot
    vein = 1 - np.abs(noise(p + (mid[:, None] - 0.5) * 0.02, 34, seed + 5) - 0.5) * 30
    c = blend(c, (52, 44, 58), np.clip(vein, 0, 1) * 0.45 * np.clip((noise(p, 8, seed + 6) - 0.45) * 5, 0, 1))
    c = blend(c, (38, 30, 24), (mid - 0.60) * 1.0)  # dirt
    return c * (0.90 + 0.20 * fine)[:, None]


def paint_cloth(p, colour, kind, seed):
    x, y, z = p.T
    broad, mid, fine = noise(p, 8, seed + 20), noise(p, 40, seed + 21), noise(p, 200, seed + 22)
    c = np.tile(np.array(colour, float), (len(p), 1)) * (0.74 + 0.42 * broad + 0.16 * (fine - 0.5))[:, None]
    round_body = np.arctan2(x, z)
    if kind == "check":
        across, up = (np.abs(x) % 0.056) / 0.056, (y % 0.056) / 0.056
        c *= (1 - 0.34 * (across < 0.42) - 0.30 * (up < 0.42))[:, None]
        c = blend(c, (112, 98, 78), 0.32 * ((np.abs(across - 0.70) < 0.06) | (np.abs(up - 0.70) < 0.06)))
    elif kind == "knit":
        c *= (0.86 + 0.28 * (np.sin(round_body * 46) > 0))[:, None]
        c *= (0.92 + 0.12 * np.sin(y * 520))[:, None]
    elif kind == "denim":
        c = blend(c, (92, 96, 104), 0.30 * np.exp(-(((y - 0.62) / 0.14) ** 2)) * (z > 0) + (fine - 0.72))
    if kind in ("denim", "work"):
        side = np.minimum(np.abs(np.abs(x) - 0.180), 1)
        c *= (1 - 0.35 * (side < 0.0035))[:, None]
        c = blend(c, (30, 26, 22), 0.55 * (np.abs(y - 1.020) < 0.004))
    elif kind in ("check", "heavy"):
        c *= (1 - 0.45 * ((np.abs(x - 0.006) < 0.0035) & (z > 0.03) & (y < 1.45)))[:, None]
    elif kind == "stripe":  # pyjamas
        out = np.where(np.abs(x) > 0.175 + 0.55 * np.clip(1.40 - y, 0, 0.1), 0.185 + (1.445 - y) * 0.30, np.where(y < 0.895, 0.105, 0.0))
        c *= (1 - 0.36 * ((np.arctan2(x - np.sign(x) * out, z + 0.012) / (2 * np.pi) * np.where(out > 0, 14, 26)) % 1 < 0.38))[:, None]
        c *= (1 - 0.40 * ((np.abs(x - 0.004) < 0.003) & (z > 0.03) & (y > 0.90)))[:, None]
    elif kind == "dots":  # a hospital gown
        row = np.floor(y / 0.030)
        across = ((np.where(np.abs(z) < 0.45 * np.abs(x), z, x) + 0.015 * (row % 2)) % 0.030) / 0.030 - 0.5
        c *= (1 - 0.42 * (np.hypot(across, (y / 0.030) % 1 - 0.5) < 0.20))[:, None]
    elif kind == "bandage":
        c *= (1 - 0.30 * (((y + 0.25 * x) % 0.0165) < 0.0030))[:, None]
    elif kind == "linen":  # a nightgown: pleats down the breast, stained in big soft clouds, filthy at the hem
        c *= (1 - 0.20 * (np.abs(((x + 0.007) % 0.014) - 0.007) < 0.0022) * (np.abs(x) < 0.062) * (z > 0) * (y > 1.27) * (y < 1.44))[:, None]
        c = blend(c, (58, 48, 35), 1.5 * (noise(p, 6, seed + 27) - 0.42) + 0.30 * (mid - 0.5))
        knees = np.clip(1.5 - np.hypot(np.abs(x) - 0.095, (y - 0.56) * 0.8) / 0.075, 0, 1) * (z > 0)
        c = blend(c, (34, 28, 20), knees * (0.10 + 0.95 * noise(p, 22, seed + 29)))
        return blend(c, (32, 27, 19), np.clip((0.72 - y) / 0.36, 0, 1) ** 1.3 * (0.55 + 0.9 * noise(p * (1, 0.35, 1), 16, seed + 28)))
    elif kind == "sport":  # a pale stripe down each side
        c = blend(c, (104, 98, 88), 0.75 * (np.abs(z + 0.004) < 0.011) * (np.abs(x) > 0.05))
    elif kind == "number":
        c = blend(c, (30, 28, 30), 0.9 * race_number(x, y))
    elif kind == "wood":
        c *= (0.72 + 0.5 * noise(p * (1, 0.06, 1), 160, seed + 26))[:, None]
    elif kind in ("helmet", "vest", "glass"):
        c = paint_gear(p, c, kind, seed)
    if kind == "leather":
        c *= (1 - 0.60 * (y < 0.030))[:, None]
    c = blend(c, (118, 108, 88), (noise(p * (1, 0.5, 1), 13, seed + 24) - 0.66) * 1.6)  # worn pale
    return blend(c, (40, 34, 25), (mid - 0.50) * 1.2 + (noise(p, 10, seed + 25) - 0.52) * 1.6)  # ground-in dirt


def race_number(x, y):
    """The strokes of 47 on a runner's chest, 1 or 0."""
    on = np.zeros(len(x), bool)
    for left, right, low, high in ((-0.036, -0.028, 1.262, 1.304), (-0.036, -0.004, 1.262, 1.270), (-0.016, -0.008, 1.236, 1.304),
                                   (0.004, 0.036, 1.296, 1.304), (0.026, 0.034, 1.236, 1.300)):
        on |= (x > left) & (x < right) & (y > low) & (y < high)
    return on


def paint_person(p, n, tag, body, seed, open_air):
    x, y, z = p.T
    mid, fine = noise(p, 45, seed + 30), noise(p, 170, seed + 31)
    face, looks = body["face"], body["looks"]
    names = ["skin", "bone", "gut", "raw"] + list(looks)
    look = np.zeros(len(p), int)
    if (tag == SHOE_TAG).any():
        look[tag == SHOE_TAG] = names.index("shoe")
    if "guts" in body:
        look[tag == DRAPE_TAG] = names.index("gut")
    if "drape" in body:
        look[tag == DRAPE_TAG] = names.index(body["drape"][0])
    if "wrap" in body:
        look[tag == WRAP_TAG] = names.index(body["wrap"][0])
    for i, gear in enumerate(body.get("gear", ())):
        look[tag == GEAR_TAG + i] = names.index(gear[0])
    layers, wounds = body["layers"], body["wounds"]
    on = np.flatnonzero(np.isin(tag, (LAYER_TAG, SOCKET_TAG)))
    q = p[on]
    distance = np.stack([l.sdf(q) - (0.0025 if l.look != "skin" else 0) for l in layers])
    look[on] = np.array([names.index(l.look) for l in layers])[distance.argmin(0)]
    hurt = np.full(len(p), 1.0)
    for w in wounds.cuts:
        hurt = np.minimum(hurt, w.sdf(p))
    hurt[np.isin(tag, (DRAPE_TAG, SHOE_TAG, LOCKS_TAG, WRAP_TAG))] = 1
    look[(hurt < 0.0035) & (tag == LAYER_TAG)] = names.index("raw")
    if wounds.inside:
        inside = np.stack([l.sdf(q) for l in wounds.inside])
        deep = inside.min(0) < 0.005
        look[on[deep]] = np.array([names.index(l.look) for l in wounds.inside])[inside.argmin(0)][deep]

    c = np.zeros((len(p), 3))
    m = look == 0
    c[m] = paint_skin(p[m], body["skin"], seed)
    if "swollen" in body:  # a leg gone bad: blue-black, darkest round the knee and ankle
        top = body["swollen"]
        bad = np.clip((top - y) / 0.16 + (mid - 0.5) * 0.9, 0, 1) * (x > 0.004) * (np.abs(x) < 0.26) * m
        c = blend(c, (62, 36, 50), bad * 0.80)
        c = blend(c, (30, 20, 30), bad * np.clip((noise(p, 13, seed + 37) - 0.46) * 3.2, 0, 0.85))
        c = blend(c, (96, 84, 50), bad * np.clip((noise(p, 17, seed + 38) - 0.66) * 4, 0, 0.6))
    if "belly" in body:
        c = paint_belly(p, c, m, body, seed)
    for i, name in enumerate(names):
        m = look == i
        if name in looks:
            c[m] = paint_cloth(p[m], *looks[name], seed + 7 * i)
    if "hem" in body:  # the band sewn round a hood's opening
        c = blend(c, body["hem"][1], np.clip((0.005 - body["hem"][0].sdf(p)) / 0.003, 0, 1) * (tag == WRAP_TAG))
    meat = np.array((56, 15, 13)) + (mid[:, None] - 0.5) * (48, 14, 12) + (fine[:, None] - 0.5) * (26, 8, 6)
    c = np.where((look == names.index("raw"))[:, None], meat, c)
    gut = np.array((60, 25, 23)) + (mid[:, None] - 0.5) * (44, 26, 20)
    c = np.where((look == names.index("gut"))[:, None], gut, c)
    old_bone = blend(np.tile(np.array((122, 106, 78.0)), (len(p), 1)), (74, 28, 18), (mid - 0.38) * 3)
    c = np.where((look == names.index("bone"))[:, None], old_bone, c)

    # Old blood: a dark rim soaked into whatever is round a wound, and what ran down from it.
    plain = np.isin(look, [0] + list(range(4, len(names))))
    soaked = np.clip(1 - hurt / (0.030 + 0.035 * mid), 0, 1) * plain
    c = blend(c, (40, 9, 8), soaked * 1.5)
    for w in wounds.cuts:
        below = np.clip((w.c[1] - y) / 0.03, 0, 1) * np.clip(1 - (w.c[1] - y) / 0.38, 0, 1) * np.clip(1.2 - np.abs(x - w.c[0]) / w.r[0], 0, 1)
        facing = np.clip(1.4 - np.linalg.norm(p[:, [0, 2]] - w.c[[0, 2]], axis=1) / (w.r[0] + 0.05), 0, 1)
        run = np.clip((noise(p * (1, 0.10, 1), 60, seed + 32) - 0.42) * 4, 0, 1)
        if "run" in body and w.bone == "Trunk":
            below = below * np.clip((y - 1.07) / 0.09, 0, 1)
        c = blend(c, (44, 10, 9), run * below * facing * 1.1 * plain * (tag != LOCKS_TAG))
    # Mouth, chin and chest.
    h = (p - HEAD_AT - face["at"]) / face["size"] + HEAD_AT
    chin = np.clip(1.25 - np.linalg.norm((h - (0.004, 1.600, 0.088)) / (0.046, 0.040, 0.05), axis=1), 0, 1)
    c = blend(c, (44, 10, 9), chin * 2.0 * (noise(p * (1, 0.5, 1), 60, seed + 36) - 0.25) * np.isin(tag, (SKIN_TAG,)))
    bib = np.clip((noise(p * (1, 0.13, 1), 48, seed + 33) - 0.44) * 4, 0, 1) * np.clip(1.3 - np.abs(x) / 0.055, 0, 1) * (z > 0.02) * np.clip((y - 1.24) * 7, 0, 1) * (y < 1.58)
    if body.get("drips"):  # a bare neck and chest: the blood runs down in thin lines
        bib *= np.clip((noise(p * (1, 0.06, 0.4), 95, seed + 39) - 0.50) * 6, 0, 1) * np.where(y > 1.44, np.clip((1.58 - y) / 0.05, 0, 1), 1)
    c = blend(c, (46, 11, 9), bib * np.where(y > 1.47, 0.45, 0.8) * plain * (tag != LOCKS_TAG))
    if "run" in body:  # a dark stream out of the mouth, down the neck and the breast
        stream = np.clip(1.5 - np.abs(x - 0.010 * np.sin(y * 11)) / 0.042, 0, 1) * np.clip((y - 0.96) / 0.16, 0, 1) * (z > 0.01) * (y < 1.60) * np.clip((noise(p * (1, 0.12, 1), 55, seed + 41) - 0.28) * 4, 0, 1)
        c = blend(c, (42, 10, 9), stream * 0.92 * plain * (tag != LOCKS_TAG))
    # Hands that dug in it.
    c = blend(c, (42, 12, 10), np.clip((0.875 - y) * 10, 0, 1) * (np.abs(x) > 0.27) * np.clip(mid * 2.2 - 0.55, 0, 1) * (tag == SKIN_TAG))
    nails = (tag == SKIN_TAG) & (np.abs(x) > 0.27) & (y < 0.735)
    c = blend(c, (34, 27, 20), 0.8 * nails)
    if "guts" in body:  # caked with the ground it drags itself over: belly, forearms and guts
        under = np.clip(z / 0.10, 0, 1) * (np.abs(x) < 0.20) * (y < 1.45) + np.clip((1.16 - y) / 0.14, 0, 1) * (np.abs(x) > 0.20)
        c = blend(c, (44, 37, 27), np.clip(under, 0, 1) * np.clip((noise(p, 20, seed + 40) - 0.34) * 2.2, 0, 0.85))
    # Mud from the ground up.
    mud = np.clip((0.40 - y) / 0.40, 0, 1) ** 1.3 * (0.35 + 1.1 * noise(p, 18, seed + 34))
    c = blend(c, (47, 40, 29), mud * np.where(tag == SHOE_TAG, 0.45, 1.0))

    head = (tag == SKIN_TAG) & (y > 1.53) & (np.abs(x) < 0.12)
    for s in (1, -1):  # sunk, bruised eyes
        socket = np.linalg.norm((h - (s * 0.031, 1.683, 0.080)) / (1.15, 0.85, 1.3), axis=1)
        c = blend(c, (30, 17, 19), np.clip((0.031 - socket) / 0.012, 0, 0.92) * head)
    c = blend(c, (26, 9, 9), np.clip((0.010 - np.abs(h[:, 1] - 1.6175 + 0.6 * face["long"] + 0.0006 * face["open"] + face["drop"] / 2) + face["drop"] / 2) / 0.006, 0, 1) * (np.abs(h[:, 0]) < face["mouth"]) * (h[:, 2] > 0.02) * (h[:, 2] < 0.088) * head)
    c = blend(c, (62, 40, 36), 0.40 * np.clip((0.0055 - np.abs(h[:, 1] - 1.6265 + 0.6 * face["long"])) / 0.003, 0, 1) * (np.abs(h[:, 0]) < face["mouth"]) * (h[:, 2] >= 0.082) * head)
    for centre, r in face["wounds"]:
        d = (np.linalg.norm((h - centre) / np.array(r), axis=1) - 1) * min(r)
        c = blend(c, (46, 11, 10), np.clip(1 - d / 0.013, 0, 1) * head)
        c = np.where(((d < 0.0015) & head)[:, None], meat * 0.9, c)
    if face["drop"]:  # nothing but a dark throat behind a jaw that hangs loose
        maw = np.clip((h[:, 1] - (1.612 - face["drop"])) / 0.010, 0, 1) * np.clip((1.622 - h[:, 1]) / 0.008, 0, 1) * np.clip((0.050 - h[:, 2]) / 0.012, 0, 1) * (h[:, 2] > -0.012) * np.clip((0.044 - np.abs(h[:, 0])) / 0.008, 0, 1)
        c = blend(c, (24, 7, 7), 0.95 * maw * head)
    if body["locks"]:  # the scalp, should the hair not cover it
        hair = Layer("hair", *body["locks"], k=0.012).sdf(p)
        c = blend(c, np.array(body["hair"], float) * 0.7, np.clip((0.004 - hair) / 0.004, 0, 1) * head)
    if body["locks"] is None and face["eyes"]:  # shaved: a shadow of stubble
        c = blend(c, (44, 38, 34), 0.45 * np.clip((h[:, 1] - 1.725 - 0.6 * np.maximum(h[:, 2], 0) + 0.02 * mid) / 0.02, 0, 1) * head)

    if not face["eyes"] and "wrap" in body:  # one stain soaked through over both eyes, worst on one side
        d = np.linalg.norm((h - (0.014, 1.680, 0.080)) / (0.060, 0.030, 0.050), axis=1) + (noise(p, 34, seed + 38) - 0.5) * 1.3
        c = blend(c, (52, 14, 11), np.clip((1.02 - d) / 0.45, 0, 0.92) * np.isin(tag, (WRAP_TAG, SKIN_TAG)))
    elif not face["eyes"]:  # black holes
        for s in (1, -1):
            spot = np.linalg.norm((h - (s * 0.031, 1.682, 0.090)) / (1.0, 0.95, 1.6), axis=1)
            streak = np.clip((noise(p * (1, 0.08, 0.3), 110, seed + 39) - 0.42) * 5, 0, 1) * np.clip((h[:, 1] - 1.600) / 0.05, 0, 1)
            run = streak * (np.abs(h[:, 0] - s * 0.031) < 0.016) * (h[:, 1] < 1.684) * (h[:, 1] > 1.605) * (h[:, 2] > 0.03)
            c = blend(c, (40, 9, 9), (np.clip((0.024 + 0.012 * mid - spot) / 0.010, 0, 1) + 0.75 * run) * np.isin(tag, (WRAP_TAG, SKIN_TAG)))
            c = blend(c, (9, 5, 6), np.clip((0.021 - np.linalg.norm((h - (s * 0.031, 1.684, 0.078)) / (1.0, 0.85, 1.2), axis=1)) / 0.005, 0, 1) * head)

    m = tag == LOCKS_TAG
    around = np.arctan2(p[m, 0], p[m, 2] + 0.01) * 0.09
    strands = noise(np.stack([around, p[m, 1] * 0.07, p[m, 2] * 0.1], 1), 150, seed + 35)
    c[m] = np.array(body["hair"], float) * (0.45 + 1.15 * strands)[:, None]
    m = tag == TEETH_TAG
    c[m] = blend(np.tile(np.array((128, 112, 76.0)), (m.sum(), 1)), (58, 30, 18), (mid[m] - 0.35) * 2.5)
    m = tag == BALL_TAG
    c[m] = np.array((84, 70, 58)) * (0.6 + 0.6 * mid[m])[:, None]
    if "paint" in body:  # what only this body has
        c = body["paint"](c, p, tag, np.array(names)[look], seed)
    # Light from above, kept in the paint: it holds the shapes together in flat light.
    c *= (0.90 + 0.14 * n[:, 1])[:, None]
    c *= np.where(tag == SOCKET_TAG, 0.88, 0.34 + 0.66 * open_air)[:, None]
    c[tag == EYE] = body.get("eyes", (214, 196, 140))
    return np.clip(c, 0, 255).astype(np.uint8)


def openness(p, n, fields):
    """How open each point is, 0 to 1: how near anything else is, a little way off the surface."""
    seen = np.ones(len(p))
    for distance, weight in ((0.010, 0.40), (0.026, 0.35), (0.060, 0.25)):
        q = p + n * distance
        d = np.full(len(q), 1.0)
        for sdf, lo, hi in fields:
            at = np.flatnonzero(np.all((q > lo - 0.07) & (q < hi + 0.07), 1))
            d[at] = np.minimum(d[at], sdf(q[at]))
        seen -= weight * np.clip(1 - d / distance, 0, 1)
    return np.clip(seen, 0, 1)


def build_person(name):
    seed = list(ZOMBIES).index(name) + 1
    rng = np.random.default_rng(seed)
    body = PEOPLE[name](rng)
    parts, fields = [], []

    def field_part(sdf, shapes, triangles, voxel, tag, atlas_scale, reach=1.0, gaps=(), bands=()):
        lo, hi = box_of(shapes)
        v, f = mesh_of(sdf, lo, hi, triangles - (800 if bands else 0), voxel, tag == LAYER_TAG)
        if bands:
            v, f = split_long(v, f, triangles, bands)
        parts.append((v, f, np.full(len(f), tag), *even_weights(v, f, shapes, reach, gaps, "guts" not in body), np.full(len(v), atlas_scale)))
        fields.append((sdf, lo, hi))

    layers, wounds = body["layers"], body["wounds"]
    wounds.gaps = slits(body["arms"], body.get("turn", 0.35 if "brute" in name else 0.0))
    shapes = [s for l in layers for s in l.adds]
    adds, cuts, _ = face_shapes(body["face"])
    _, _, torn = face_shapes(body["face"])
    head = Layer("skin", adds, cuts + torn, k=0.011)
    field_part(head.sdf, adds, body.get("skull", 1650), 0.0042, SKIN_TAG, 2.0)
    thick, claw, *wrists = body["hand"]
    for side, s in (("Left", 1), ("Right", -1)):
        hand = Layer("skin", fingers(side, s, thick, claw, wrists[0 if s == 1 else -1]) + body.get("talons", lambda *_: [])(side, s), k=0.0045)
        field_part(hand.sdf, hand.adds, 700 if "talons" in body else 560, 0.0028, SKIN_TAG, 1.25)
        if "guts" in body:  # no feet
            strand = Layer("gut", body["guts"][side], k=0.007)
            field_part(strand.sdf, strand.adds, 760, 0.0040, DRAPE_TAG, 1.0)
            parts[-1] = (*parts[-1][:3], *gut_weights(parts[-1][0], side), parts[-1][5])
            continue
        size = body["shoes"][0 if s == 1 else 1]
        if size:
            upper, sole, high = shoe(side, s, size, body["shaft"])
            if side in body.get("splay", {}):
                upper, sole = ([Turned(a, AT[side + "Foot"], body["splay"][side]) for a in part] for part in (upper, sole))
            boot = [Layer("shoe", upper, k=0.012), Layer("shoe", sole, k=0.006)]
            field_part(lambda p, boot=boot: np.minimum(boot[0].sdf(p), boot[1].sdf(p)), upper + sole, 330 if high else 420, 0.0045, SHOE_TAG, 1.0)
            if high:
                field_part(Layer("shoe", high).sdf, high, 90, 0.0045, SHOE_TAG, 1.0)
        else:
            shapes_of = bare_foot(side, s, body.get("bare", 1.40 if "brute" in name else 1.0))
            shapes_of += body.get("toe_claws", lambda *_: [])(side, s)
            if side in body.get("splay", {}):
                shapes_of = [Turned(a, AT[side + "Foot"], body["splay"][side]) for a in shapes_of]
            foot = Layer("skin", shapes_of, k=0.0025)
            field_part(foot.sdf, foot.adds, 460 if "toe_claws" in body else 620, 0.0030, SKIN_TAG, 1.0)
    # The shoulder's own inside, a little under the skin, that never turns with the arm: when the arm
    # is lifted the skin round the joint folds in, and this keeps the shoulder round.
    for side, s, (r, _), drop in zip(("Left", "Right"), (1, -1), body["arms"], body.get("drops", (0, 0))):
        roll = Cone(side + "Shoulder", AT[side + "Arm"] + (-s * 1.1 * r, 0.12 * r + 0.3 * drop, -0.004), AT[side + "Arm"] + (s * 0.15 * r, -drop / 2, -0.004), 0.80 * r, 0.80 * r - drop / 2)
        core = lambda p, roll=roll: np.maximum(body_sdf(p, layers, wounds) + 0.007, roll.sdf(p))
        v, f = mesh_of(core, roll.lo, roll.hi, 130, 0.007)
        parts.append((v, f, np.full(len(f), SOCKET_TAG), np.tile([NAMES.index(roll.bone), 0, 0, 0], (len(v), 1)), np.tile([1.0, 0, 0, 0], (len(v), 1)), np.full(len(v), 0.8)))
    if body["locks"]:
        hair = Layer("hair", *body["locks"], k=0.012)
        field_part(hair.sdf, hair.adds, 620, 0.0050, LOCKS_TAG, 1.0)
        # Hair hangs from the skull and never from the neck, but for the `loose` ends of long hair: a
        # head thrown back would hold them out like spikes.
        hair_y = parts[-1][0][:, 1]
        ends = np.clip((1.70 - hair_y) / 0.14, 0, 1) * np.clip((0.02 - parts[-1][0][:, 2]) / 0.06, 0, 1) if "loose" in body else 0 * hair_y
        neck = [NAMES.index("Neck"), NAMES.index("Spine2")] if "loose" in body else [0, 0]
        parts[-1] = (*parts[-1][:3], np.tile([NAMES.index("Head"), *neck, 0], (len(ends), 1)), np.stack([1 - ends, ends * (1 - ends), ends**2, 0 * ends], 1), parts[-1][5])
    if "wrap" in body:  # a hood or a bandage: it goes with the skull
        wrap = body["wrap"][1]
        field_part(wrap.sdf, wrap.adds, body["wrap"][2], 0.0045, WRAP_TAG, 1.3)
        count = len(parts[-1][0])
        parts[-1] = (*parts[-1][:3], np.tile([NAMES.index("Head"), 0, 0, 0], (count, 1)), np.tile([1.0, 0, 0, 0], (count, 1)), parts[-1][5])
    for i, (_, layer, count, bone) in enumerate(body.get("gear", ())):  # hard things: each goes with one bone
        field_part(layer.sdf, layer.adds, count, 0.0040, GEAR_TAG + i, 1.9 if bone == "Head" else 1.2)
        count = len(parts[-1][0])
        parts[-1] = (*parts[-1][:3], np.tile([NAMES.index(bone), 0, 0, 0], (count, 1)), np.tile([1.0, 0, 0, 0], (count, 1)), parts[-1][5])
    if "drape" in body:
        v, f, j, w = drape(rng=rng, **body["drape"][1])
        parts.append((v, f, np.full(len(f), DRAPE_TAG), j, w, np.ones(len(v))))
    for v, f, tag, bone in face_bits(body["face"], rng):
        parts.append((v, f, np.full(len(f), tag), np.tile([NAMES.index(bone), 0, 0, 0], (len(v), 1)), np.tile([1.0, 0, 0, 0], (len(v), 1)), np.full(len(v), 1.6)))

    # The body itself gets every triangle that is left.
    left = MOST_TRIANGLES - 30 - sum(len(part[1]) for part in parts)
    field_part(lambda p: body_sdf(p, layers, wounds), shapes, left, VOXEL, LAYER_TAG, 1.0, body.get("reach", 2.0 if "brute" in name else 1.0), wounds.gaps, body.get("bands", ()))

    start = np.cumsum([0] + [len(part[0]) for part in parts])
    pos, tris, tags, joints, weight, scale = (np.concatenate(a) for a in zip(*parts))
    tris = np.concatenate([part[1] + at for part, at in zip(parts, start)])
    colour = lambda p, n, tag: paint_person(p, n, tag, body, seed, openness(p, n, fields))
    return finish(pos, tris, tags, joints, weight, scale, colour)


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


def write_glb(path, name, pos, nor, uv, tris, tags, joints, weight, image, glow=(0.55, 0.42, 0.16)):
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

    primitives = [primitive(0, tags != EYE)] + ([primitive(1, tags == EYE)] if (tags == EYE).any() else [])  # a listener has no eyes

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
             "emissiveFactor": list(glow)},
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
THINNEST = {"Neck": 0.07, "Head": 0.11, "Shoulder": 0.05, "Arm": 0.065, "ForeArm": 0.06, "Hand": 0.07, "Leg": 0.07, "Foot": 0.07}


def hit_radii(pos, joints, weight, tris, tags):
    """For each part, the radius that holds most of the skin round its bone."""
    body = np.unique(tris[np.isin(tags, (FLESH, SKIN_TAG, LAYER_TAG, SHOE_TAG)) | (tags >= GEAR_TAG)])
    main = joints[body, weight[body].argmax(1)]
    out = []
    for a, b in PARTS:
        sides = ("Left", "Right") if a not in AT else ("",)
        found = []
        for side in sides:
            start, end = side + a, side + b
            owners = [start] + (["Spine1"] if start == "Spine" else []) + (["Jaw"] if start == "Head" else [])
            v = pos[body][np.isin(main, [NAMES.index(n) for n in owners])]
            if a == "UpLeg" and (tags == LAYER_TAG).any():
                v = v[v[:, 1] < 0.70]  # not the hem of a jacket that swings with the leg
            if not len(v) and a == "Hips":  # under a belly nothing goes with the hips alone
                v = pos[body][((joints[body] == NAMES.index(a)) * weight[body]).sum(1) > 0.2]
            if not len(v):
                found.append(0.0)  # a crawler's legs
                continue
            ab = AT[end] - AT[start]
            t = np.clip((v - AT[start]) @ ab / (ab @ ab), 0, 1)
            found.append(np.percentile(np.linalg.norm(v - AT[start] - t[:, None] * ab, axis=1), 90))
        thinnest = 0.065 if a == "UpLeg" and (tags == LAYER_TAG).any() else THINNEST.get(a, 0.0)  # a runner's thigh
        out.append(max(float(np.mean(found)), thinnest))
    return out


def check(name, pos, tris, joints, weight, image):
    if name in SPECIAL or name in PEOPLE:
        assert len(tris) <= MOST_TRIANGLES, f"{len(tris)} triangles"
    assert np.allclose(weight.sum(1), 1), "weights do not add up"
    assert tris.max() < len(pos) and len(tris) < 16000, f"{len(tris)} triangles"
    assert 1.75 < pos[:, 1].max() < 2.0 and pos[:, 1].min() > -0.03, f"height {pos[:, 1].min()} to {pos[:, 1].max()}"
    assert image.shape == (TEXTURE, TEXTURE, 3)
    for bone in ("Jaw", "LeftHandIndex3", "RightHandPinky3", "RightToeBase", "Head", "LeftForeArm"):
        assert ((joints == NAMES.index(bone)) & (weight > 0.5)).any(), f"nothing follows {bone}"


# Hit sizes that are set by hand in `hit.rs`, whose comments say why. The row printed is the measured one.
BY_HAND = {"zombie_bloater": ": keep the belly at 0.330", "zombie_riot": ": keep the hips at 0.154"}


def main(args):
    only = args[args.index("--only") + 1] if "--only" in args else None
    args = [a for a in args if a not in ("--only", only)]
    out = Path(args[0]) if args else OUT
    out.mkdir(parents=True, exist_ok=True)
    for name in ZOMBIES:
        if only and name != only:
            continue
        AT.update({n: np.array(p, float) for n, (_, p) in BONES.items()} | (GUT_REST if name == "zombie_crawler" else {}))
        pos, nor, uv, tris, tags, joints, weight, image = build(name)
        check(name, pos, tris, joints, weight, image)
        write_glb(out / f"{name}.glb", name, pos, nor, uv, tris, tags, joints, weight, image, **({"glow": BERSERK_GLOW} if name == "zombie_berserker" else {}))
        radii = ", ".join(f"{r:.3f}" for r in hit_radii(pos, joints, weight, tris, tags))
        print(f"{name}: {len(tris)} triangles, {(out / f'{name}.glb').stat().st_size // 1024} KB\n    // {name}{BY_HAND.get(name, '')}\n    [{radii}],", flush=True)
    if not only and not args:
        write_walk(WALK_RS)
    print(f"CYCLE_METRES = {cycle_metres():.2f}")


if __name__ == "__main__":
    main(sys.argv[1:])
