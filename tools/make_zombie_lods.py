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
MOST_TRIANGLES = 2200  # of a light body; the oldest ones are a hair over
# Furthest a surface may move, as a share of the body's size. Generous: it is seen from 14 m on.
ERROR = 0.03
# The bodies whose eyes are brought out in the light copy; the others stay as they were made.
PEOPLE = ("zombie_walker", "zombie_brute")
TYPES = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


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


def lighten(gltf, blob, primitive, person):
    kept = {name: read(gltf, blob, index) for name, index in primitive["attributes"].items()}
    indices = read(gltf, blob, primitive["indices"]).astype(np.uint32).ravel()
    if len(indices) < 600 and person and primitive["material"] == 1:
        # The eyes: a light face is rounder than the full one and would cover them, so bring them out.
        kept["POSITION"][:, 2] += 0.008
        accessors = gltf["accessors"]
        attributes = {name: write(gltf, blob, data, accessors[primitive["attributes"][name]], 34962) for name, data in kept.items()}
        faces = write(gltf, blob, indices.astype("<u2"), {"componentType": 5123, "type": "SCALAR"}, 34963)
        return primitive | {"attributes": attributes, "indices": faces}
    if len(indices) < 600:
        return primitive  # already tiny
    positions = np.ascontiguousarray(kept["POSITION"], np.float32)
    looks = np.ascontiguousarray(np.hstack([kept["NORMAL"], kept["TEXCOORD_0"]]), np.float32)
    out = np.zeros_like(indices)
    count = meshoptimizer.simplify_with_attributes(
        out, indices, positions, looks, np.array([0.3, 0.3, 0.3, 1.0, 1.0], np.float32),
        target_index_count=int(len(indices) * SHARE) // 3 * 3, target_error=ERROR)
    used, light = np.unique(out[:count], return_inverse=True)
    accessors = gltf["accessors"]
    attributes = {name: write(gltf, blob, data[used], accessors[primitive["attributes"][name]], 34962)
                  for name, data in kept.items()}
    index_like = {"componentType": 5123, "type": "SCALAR"}
    faces = write(gltf, blob, light.astype("<u2").reshape(-1), index_like, 34963)
    return primitive | {"attributes": attributes, "indices": faces}


def triangles(gltf, mesh):
    return sum(gltf["accessors"][p["indices"]]["count"] // 3 for p in mesh["primitives"])


names = sys.argv[1:] or [p.stem for p in sorted(MODELS.glob("zombie_*.glb")) if p.stem != "zombie_berserker"]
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
    far = {"name": full["name"] + "_far", "primitives": [lighten(gltf, blob, p, path.stem.startswith(PEOPLE)) for p in full["primitives"]]}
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
