"""Adds a light copy of each walker's body to its .glb, drawn when the zombie is far away.

    pip install numpy meshoptimizer
    python tools/make_zombie_lods.py [zombie_crawler ...]      (default: every body)

The new mesh is called `<name>_far`, has about a fifth of the triangles and uses the same bones and
material, so the game only has to swap the mesh (`zombies.rs::swap_far_bodies`). The node that
holds it is in no scene, so nothing draws it; without one Bevy drops the mesh's bone weights.
Running it again rebuilds the far mesh from the full one.
"""
import ctypes
import json
import struct
import sys
from pathlib import Path

import meshoptimizer
import numpy as np

# The Python wrapper forgets to say what this function takes, and guesses wrong.
sizes, floats, unsigned = ctypes.c_size_t, ctypes.POINTER(ctypes.c_float), ctypes.POINTER(ctypes.c_uint)
simplify = meshoptimizer.simplifier.lib.meshopt_simplifyWithAttributes
simplify.argtypes = [unsigned, unsigned, sizes, floats, sizes, sizes, floats, sizes, floats, sizes,
                     ctypes.POINTER(ctypes.c_ubyte), sizes, ctypes.c_float, ctypes.c_uint, floats]
simplify.restype = sizes

MODELS = Path(__file__).parent.parent / "crates/zs_game/assets/models/zombies"
SHARE = 0.20
PEOPLE_TRIANGLES = 2130  # of the new bodies' light copies, without the eyes
MOST_TRIANGLES = 2200  # of a light body; the oldest ones are a hair over
# Furthest a surface may move, as a share of the body's size. Generous: it is seen from 14 m on.
ERROR = 0.03
# A smooth helmet shows every corner that a head hides: its middle and half its size, for those who wear one.
ROUND, HELMETS = 2.5, {"zombie_riot": ((0, 1.738, -0.012), (0.126, 0.138, 0.148))}
# The bodies made light with no face turned inside out and the eyes brought out; the others stay as they were made.
PEOPLE = ("zombie_walker", "zombie_brute", "zombie_sprinter", "zombie_limper", "zombie_listener", "zombie_crawler", "zombie_screamer", "zombie_bloater", "zombie_riot", "zombie_berserker")
# A long gown is two thin sheets, which come through each other when made light: these keep theirs whole.
GOWNS = ("zombie_screamer",)
# How much a joint is worth against flatness, tried in turn. The berserker's claws, spine and hard muscle would
# otherwise leave nothing for its elbows and knees.
JOINTS = {"zombie_berserker": (0.5, 1.2, 2.2)}
# The bends in which no face may turn either, in degrees about the zombie's left-right line.
BENDS = (("ForeArm", -90), ("Arm", -90), ("Arm", -150), ("UpLeg", -60), ("UpLeg", -90), ("Leg", 90))
TYPES = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


def read(gltf, blob, index):
    accessor = gltf["accessors"][index]
    view = gltf["bufferViews"][accessor["bufferView"]]
    dtype, width = np.dtype(TYPES[accessor["componentType"]]), WIDTH[accessor["type"]]
    assert view.get("byteStride", dtype.itemsize * width) == dtype.itemsize * width, "interleaved"
    start = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
    return np.frombuffer(blob, dtype, accessor["count"] * width, start).reshape(-1, width).copy()


def write(gltf, blob, data, like, target):
    blob.extend(b"\0" * (-len(blob) % 4))
    gltf["bufferViews"].append({"buffer": 0, "byteOffset": len(blob), "byteLength": data.nbytes, "target": target})
    accessor = {k: v for k, v in like.items() if k in ("componentType", "type", "normalized")}
    accessor |= {"bufferView": len(gltf["bufferViews"]) - 1, "count": len(data)}
    if "min" in like and accessor["type"] == "VEC3":
        accessor |= {"min": data.min(0).tolist(), "max": data.max(0).tolist()}
    blob.extend(data.tobytes())
    gltf["accessors"].append(accessor)
    return len(gltf["accessors"]) - 1


def bent(gltf, blob, kept):
    """The points and their directions in each of the `BENDS`, left and right, and how much of each
    point goes with each joint."""
    nodes, [skin] = gltf["nodes"], gltf["skins"]
    names = [nodes[j]["name"].split(":")[-1] for j in skin["joints"]]
    pivots = -read(gltf, blob, skin["inverseBindMatrices"]).reshape(-1, 4, 4)[:, 3, :3].astype(float)  # the rest pose has no turns

    def carried(node):
        return [node, *(n for child in nodes[node].get("children", []) for n in carried(child))]

    weights = kept["WEIGHTS_0"].astype(float)
    weights /= weights.sum(1, keepdims=True)
    poses, shares = [], {}
    for side in ("Left", "Right"):
        for joint, degrees in BENDS:
            at = names.index(side + joint)
            moving = np.isin(skin["joints"], carried(skin["joints"][at]))
            share = shares[side + joint] = (weights * moving[kept["JOINTS_0"]]).sum(1, keepdims=True)
            c, s = np.cos(np.radians(degrees)), np.sin(np.radians(degrees))
            turn = np.array([(1, 0, 0), (0, c, -s), (0, s, c)]).T
            points, ways = kept["POSITION"].astype(float), kept["NORMAL"].astype(float)
            poses.append((points + share * ((points - pivots[at]) @ turn + pivots[at] - points), ways + share * (ways @ turn - ways)))
    return poses, np.hstack(list(shares.values()))


def thin(faces, positions, looks, count, error, border=False, joint=0.0):
    out = np.zeros(faces.size, np.uint32)
    kept = meshoptimizer.simplify_with_attributes(
        out, faces.astype(np.uint32).ravel(), positions, looks, np.array([0.3, 0.3, 0.3, 1.0, 1.0] + [joint] * (looks.shape[1] - 5), np.float32),
        target_index_count=max(count, 0) * 3, target_error=error, options=int(border))
    return out[:kept].reshape(-1, 3)


class Whole:
    """Makes a mesh light without turning any part of it inside out, which the plain way does to
    fingers and torn edges."""

    def __init__(self, faces, positions, looks, poses, gown=False, pin=None):
        self.poses, self.cloth = poses, faces[:0]
        # Points on one spot are one place: the picture's seams part them.
        self.place = np.unique(positions, axis=0, return_inverse=True)[1].reshape(-1)
        a, b, c = self.place[faces].T
        sized = (a != b) & (b != c) & (c != a)
        if gown or sized.mean() < 0.996:  # a few without any size do no harm; many use up the budget
            faces = faces[sized]
            if pin is not None:
                pin = pin[sized]
        self.pin = pin
        if gown:
            piece = self.gown(faces, positions)
            self.cloth, faces = faces[piece], faces[~piece]
        self.faces, self.positions, self.looks, self.normals = faces, positions, looks, looks[:, :3]
        self.weighed = looks  # what the lightening goes by
        self.own = {tuple(t) for t in np.sort(self.place[faces], 1).tolist()}
        # Which way round each point's piece of the picture lies.
        self.lies = np.zeros(len(positions))
        np.add.at(self.lies, faces, self.flat(faces)[:, None])

    def gown(self, faces, positions):
        """Which faces are of the one piece that is widest below the knees."""
        low = np.flatnonzero(positions[:, 1] < 0.5)
        spots, piece = self.place[faces], np.zeros(len(faces), bool)
        inside = np.zeros(self.place.max() + 1, bool)
        inside[self.place[low[np.abs(positions[low, 0]).argmax()]]] = True
        while True:
            more = inside[spots].any(1)
            if (more == piece).all():
                return piece
            piece = more
            inside[spots[piece]] = True

    def flat(self, faces):
        """The signed area of each triangle in the picture, in dots."""
        a, b, c = (self.looks[faces[:, i], 3:5] * 512 for i in range(3))
        b, c = b - a, c - a
        return (b[:, 0] * c[:, 1] - b[:, 1] * c[:, 0]) / 2

    def turned(self, faces):
        """How much of each new triangle looks away from what it stands for, in square metres: at rest
        or, over a square centimetre, with a joint bent. The first are marked in the second answer,
        with those that lie the wrong way round in the picture and so show the paint of something else."""
        area, rest = np.zeros(len(faces)), None
        for points, normals in [(self.positions, self.normals), *self.poses]:
            a, b, c = (points[faces[:, i]] for i in range(3))
            way = np.cross(b - a, c - a)
            size = np.linalg.norm(way, axis=1) / 2
            away = ((way * normals[faces].sum(1)).sum(1) < 0) & (size > (5e-6 if rest is None else 1e-4))
            area = np.maximum(area, size * away)
            if rest is None:
                rest = away | (self.flat(faces) * np.sign(self.lies[faces].sum(1)) < -6)
                area = np.maximum(area, 5e-6 * rest)
        for i in np.flatnonzero(area):
            if tuple(sorted(self.place[faces[i]].tolist())) in self.own:
                area[i] = rest[i] = 0
        return area, rest

    def sound(self, new, old):
        """Whether `new` triangles may take the place of `old`: none is turned, or less than before."""
        (area, rest), (area_old, rest_old) = self.turned(new), self.turned(old)
        better = area.sum() < area_old.sum() * 0.99 and rest.sum() <= rest_old.sum()
        return (better or not area.any()) and all(len(set(t)) == 3 for t in self.place[new].tolist())

    def pulled(self, faces, one):
        """The mesh with a corner of triangle `one` pulled onto another, or None."""
        spots, best = self.place[faces], None
        for u, v in [(u, v) for u in faces[one] for v in faces[one] if u != v]:
            here = spots == self.place[u]
            if (faces[here] != u).any():
                continue  # a seam runs through it
            ring, other = here.any(1), (spots == self.place[v]).any(1)
            if len(np.intersect1d(spots[ring], spots[other])) > 4:
                continue  # it would pinch the surface
            new = np.where(faces[ring] == u, v, faces[ring])
            new = new[(self.place[new] == self.place[v]).sum(1) == 1]
            far = np.linalg.norm(self.positions[u] - self.positions[v])
            if (best is None or far < best[0]) and self.sound(new, faces[ring]):
                best = far, np.concatenate([faces[~ring], new])
        return best and best[1]

    def swapped(self, faces, one):
        """The mesh with an edge of triangle `one` laid the other way across its square, or None."""
        spots = self.place[faces]
        for a, b, c in (np.roll(faces[one], -i) for i in range(3)):
            pair = np.flatnonzero((faces == a).any(1) & (faces == b).any(1))
            if len(pair) != 2:
                continue
            [d] = set(faces[pair[pair != one][0]].tolist()) - {int(a), int(b)}
            joined = (spots == self.place[c]).any(1) & (spots == self.place[d]).any(1)
            new = np.array([(a, d, c), (d, b, c)], faces.dtype)
            if not joined.any() and self.sound(new, faces[pair]):
                return np.concatenate([np.delete(faces, pair, 0), new])
        return None

    def mended(self, faces):
        stuck = set()
        while True:
            bad = [i for i in np.flatnonzero(self.turned(faces)[0]) if tuple(faces[i].tolist()) not in stuck]
            if not bad:
                return faces
            better = self.pulled(faces, bad[0])
            better = self.swapped(faces, bad[0]) if better is None else better
            if better is None:
                stuck.add(tuple(faces[bad[0]].tolist()))
            else:
                faces = better

    def trimmed(self, faces, most):
        """Its smallest triangles gone, one by one, until `most` are left."""
        stuck = set()
        while len(faces) > most:
            a, b, c = (self.positions[faces[:, i]] for i in range(3))
            for i in np.argsort(np.linalg.norm(np.cross(b - a, c - a), axis=1)):
                name = tuple(faces[i].tolist())
                fewer = None if name in stuck else self.pulled(faces, i)
                if fewer is not None:
                    faces = fewer
                    break
                stuck.add(name)
            else:
                raise ValueError("nothing left to take away")
        return faces

    def behind(self, faces):
        """How much of the insides of the faces shows, in square centimetres of picture, over sixteen
        views of the body at rest (which count twenty times) and in every bend."""
        a, b, c = (self.positions[faces[:, i]] for i in range(3))
        dots = np.ceil(np.linalg.norm(np.cross(b - a, c - a), axis=1) / 2 * 4e4).astype(int)
        of = np.repeat(np.arange(len(faces)), dots)
        u, v = (np.arange(len(of)) * k % 1 for k in (0.7548776662, 0.5698402910))  # spread evenly
        u, v = np.where(u + v > 1, (1 - u, 1 - v), (u, v))
        total = 0
        for n, points in enumerate([self.positions, *(p for p, _ in self.poses)]):
            a, b, c = (points[faces[:, i]].astype(float) for i in range(3))
            way, spots = np.cross(b - a, c - a), a[of] + u[:, None] * (b - a)[of] + v[:, None] * (c - a)[of]
            for turn in range(16):  # every other one from a little above, which sees into other gaps
                angle, above = turn * np.pi / 8, turn % 2 * 0.15
                look = np.array((np.sin(angle) * np.cos(above), np.sin(above), np.cos(angle) * np.cos(above)))
                up = np.array((-np.sin(angle) * np.sin(above), np.cos(above), -np.cos(angle) * np.sin(above)))
                column = ((spots @ (np.cos(angle), 0, -np.sin(angle)) + 1.5) * 100).astype(int)
                cell, near = column * 400 + ((spots @ up + 1) * 100).astype(int), spots @ look
                front = (way @ look > 0)[of]
                nearest = np.full((2, 120000), -9.0)
                np.maximum.at(nearest[0], cell[front], near[front])
                np.maximum.at(nearest[1], cell[~front], near[~front])
                cover = np.max([np.roll(nearest[0], by) for by in (0, 1, -1, 400, -400)], 0)  # no lone dots at an outline
                total += int((nearest[1] > cover + 0.004).sum()) * (1 if n else 20)
        return total

    def keep_round(self, points):
        """Lets the shape and paint of `points` count for more, so that they keep more triangles."""
        self.weighed = self.looks.copy()
        self.weighed[points, :5] *= ROUND

    def light(self, most, joints=(0.0, 0.1, 0.3)):
        """At most `most` triangles. What a turned one that cannot be mended stood for is kept as it
        was, and the rest made light again. No answer has a triangle turned at rest. It is made in
        many ways, and the one that shows least of its insides is taken."""
        found, poses, most = [], self.poses, most - len(self.cloth)
        for joint, bends, aim in [(j, b, most - less) for j in joints for b in ([], poses) for less in (0, 100, 200)]:
            kept, self.poses = (self.pin.copy() if self.pin is not None else np.zeros(len(self.faces), bool)), bends
            for _ in range(5):
                again = bool(kept.any())
                light = thin(self.faces[~kept], self.positions, self.weighed, aim - int(kept.sum()), ERROR * 5 if again else ERROR, again, joint)
                light = self.mended(np.concatenate([light, self.faces[kept]]))
                area, rest = self.turned(light)
                if not rest.any():
                    try:
                        found.append(self.trimmed(light, most))
                    except ValueError:
                        pass  # it stays too heavy
                if not area.any() or kept.sum() > most * 0.4:
                    break
                kept |= np.isin(self.place[self.faces], self.place[light[rest if rest.any() else area > 0]]).any(1)
        assert found, "no light copy without turned faces"
        self.poses = poses
        return min((np.concatenate([light, self.cloth]).astype(np.uint32) for light in found), key=self.behind)


def bring_out(eyes, normals, skin, faces):
    """Moves each eye forward until it is clear of the light face, which is flatter than the full one:
    4 mm, or just enough where the face stands further out."""
    a, b, c = (skin[faces[:, i]].astype(float) for i in range(3))
    b, c = b - a, c - a
    area = b[:, 0] * c[:, 1] - b[:, 1] * c[:, 0]
    a, b, c, area = (x[np.abs(area) > 1e-9] for x in (a, b, c, area))
    for side in (eyes[:, 0] > 0, eyes[:, 0] <= 0):
        cover = 0.0
        for p in eyes[side & (normals[:, 2] > 0.8)]:
            q = p[:2] - a[:, :2]
            u, v = (q[:, 0] * c[:, 1] - q[:, 1] * c[:, 0]) / area, (b[:, 0] * q[:, 1] - b[:, 1] * q[:, 0]) / area
            over = a[:, 2] + u * b[:, 2] + v * c[:, 2] - p[2]
            cover = max([cover, *over[(u >= 0) & (v >= 0) & (u + v <= 1) & (over < 0.012)]])  # further out is hair
        eyes[side, 2] += max(0.004, cover + 0.001)


def lighten(gltf, blob, primitive, person, skin, gown=False, helmet=None, **more):
    kept = {name: read(gltf, blob, index) for name, index in primitive["attributes"].items()}
    indices = read(gltf, blob, primitive["indices"]).astype(np.uint32).reshape(-1, 3)
    eyes = primitive["material"] == 1
    if len(indices) < 200 and not (person and eyes):
        return primitive  # already tiny
    positions = np.ascontiguousarray(kept["POSITION"], np.float32)
    if person and eyes:
        bring_out(kept["POSITION"], kept["NORMAL"], *skin)
        light = indices
    else:
        looks = np.ascontiguousarray(np.hstack([kept["NORMAL"], kept["TEXCOORD_0"]]), np.float32)
        if person:
            poses, shares = bent(gltf, blob, kept)
            looks = np.ascontiguousarray(np.hstack([looks, shares]), np.float32)
            pin = None
            if "joints" in more:
                nodes, [rig] = gltf["nodes"], gltf["skins"]
                jnames = [nodes[j]["name"].split(":")[-1] for j in rig["joints"]]
                w = kept["WEIGHTS_0"].astype(float)
                w /= w.sum(1, keepdims=True)
                piv = -read(gltf, blob, rig["inverseBindMatrices"]).reshape(-1, 4, 4)[:, 3, :3].astype(float)
                pin = np.zeros(len(indices), bool)
                for side in ("Left", "Right"):
                    for up, dn in (("UpLeg", "Leg"), ("Arm", "ForeArm")):
                        iu, id_ = jnames.index(side + up), jnames.index(side + dn)
                        wu = (w * (kept["JOINTS_0"] == iu)).sum(1)
                        wd = (w * (kept["JOINTS_0"] == id_)).sum(1)
                        jy = piv[id_, 1]
                        pin |= (wu[indices].max(1) > 0.2) & (wd[indices].max(1) > 0.2) & (np.abs(positions[indices, 1] - jy).max(1) < 0.03)
                print(f"PINNED {int(pin.sum())} knee/elbow seam tris")
            whole = Whole(indices, positions, looks, poses, gown, pin=pin)
            if helmet:
                away = np.linalg.norm((positions - helmet[0]) / helmet[1], axis=1)
                whole.keep_round((away > 0.94) & (positions[:, 1] > 1.64) & (positions[:, 2] < 0.10))  # its outside
            light = whole.light(PEOPLE_TRIANGLES, **more)
            skin[:] = positions, light
        else:
            light = thin(indices, positions, looks, int(indices.size * SHARE) // 3, ERROR)
    used, light = np.unique(light, return_inverse=True)
    accessors = gltf["accessors"]
    attributes = {name: write(gltf, blob, data[used], accessors[primitive["attributes"][name]], 34962)
                  for name, data in kept.items()}
    index_like = {"componentType": 5123, "type": "SCALAR"}
    faces = write(gltf, blob, light.astype("<u2").reshape(-1), index_like, 34963)
    return primitive | {"attributes": attributes, "indices": faces}


def triangles(gltf, mesh):
    return sum(gltf["accessors"][p["indices"]]["count"] // 3 for p in mesh["primitives"])


names = sys.argv[1:] or [p.stem for p in sorted(MODELS.glob("zombie_*.glb"))]
for path in [MODELS / f"{name}.glb" for name in names]:
    raw = path.read_bytes()
    size = struct.unpack("<I", raw[12:16])[0]
    gltf = json.loads(raw[20:20 + size])
    blob = bytearray(raw[28 + size:28 + size + struct.unpack("<I", raw[20 + size:24 + size])[0]])
    if len(gltf["meshes"]) == 2:
        # Made before: the far mesh's data is the tail of the file. Cut it off and start over.
        far = [p for p in gltf["meshes"].pop()["primitives"] if p not in gltf["meshes"][0]["primitives"]]
        first = min(min(p["attributes"].values()) for p in far)
        view = gltf["accessors"][first]["bufferView"]
        del blob[gltf["bufferViews"][view]["byteOffset"]:]
        del gltf["accessors"][first:], gltf["bufferViews"][view:]
        assert gltf["nodes"].pop()["mesh"] == 1
    [full] = gltf["meshes"]
    skin = []
    far = {"name": full["name"] + "_far", "primitives": [lighten(gltf, blob, p, path.stem.startswith(PEOPLE), skin, path.stem in GOWNS, HELMETS.get(path.stem), **({"joints": JOINTS[path.stem]} if path.stem in JOINTS else {})) for p in full["primitives"]]}
    gltf["meshes"].append(far)
    assert path.stem.startswith(("zombie_male", "zombie_female")) or triangles(gltf, far) <= MOST_TRIANGLES, f"{path.stem}: {triangles(gltf, far)} triangles"
    gltf["nodes"].append({"name": far["name"], "mesh": 1, "skin": 0})
    blob.extend(b"\0" * (-len(blob) % 4))
    gltf["buffers"][0]["byteLength"] = len(blob)
    text = json.dumps(gltf, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    head = struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(blob))
    path.write_bytes(head + struct.pack("<I4s", len(text), b"JSON") + text + struct.pack("<I4s", len(blob), b"BIN\0") + blob)
    print(f"{path.name}: {triangles(gltf, full)} -> {triangles(gltf, far)} triangles, {len(raw) // 1024} -> {path.stat().st_size // 1024} KB")
