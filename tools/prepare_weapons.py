#!/usr/bin/env python3
"""Bakes downloaded gun models into the form RadDead loads.

    python tools/prepare_weapons.py M1911.glb G19.glb AK47.glb
    python tools/prepare_weapons.py --aligned DIR      # M4, shotgun, AWM
    python tools/prepare_weapons.py --smg P90.glb UMP9.glb

Each source file is wrapped in one extra root node that
  1. turns the gun so the muzzle points to -z (the camera's forward),
  2. scales it to its real size in metres, and
  3. moves the origin to the spot where the shooting hand holds it,
so the game can put the origin straight into the hand. Materials are made
non-metallic and lit (a metallic surface with no reflections draws black on a
phone), and the unlit extension is dropped. The binary data is not touched.

Writes wpn_m1911.glb, wpn_g19.glb, wpn_ak47.glb (with --aligned
wpn_m4, wpn_shotgun and wpn_awm, with --smg wpn_p90 and wpn_ump9) into
crates/zs_game/assets/models/. Standard library only. The numbers below must
stay in step with GRIPS in crates/zs_game/src/weapons.rs.

The AK-47, M1911, Glock 19, P90 and UMP9 now come from `tools/replace_guns.py`; running the
plain or `--smg` forms of this script would overwrite them with the old Sketchfab models.
"""

import json
import math
import struct
import sys
from pathlib import Path

OUT_DIR = Path(__file__).resolve().parent.parent / "crates" / "zs_game" / "assets" / "models"

# name: (turn about Y in degrees, scale to metres, grip point after turning and scaling)
GUNS = {
    "wpn_m1911": (-90.0, 0.0433, (0.0, -0.005, 0.070)),
    "wpn_g19": (90.0, 0.0375, (0.0, -0.005, 0.055)),
    "wpn_ak47": (180.0, 0.0873, (0.006, -0.130, 0.100)),
}

# The second set (Aligned Games, CC BY 4.0) is already modelled in metres with the
# muzzle toward -z, so it is not turned or scaled; only the origin moves to the grip.
# source file: (output name, grip point)
ALIGNED = {
    "ar_m4": ("wpn_m4", (0.0, -0.010, 0.190)),
    "shotgun_pump": ("wpn_shotgun", (0.0, 0.060, 0.250)),
    "sniper_awm": ("wpn_awm", (0.0, -0.005, 0.330)),
}

# The two submachine guns ("P90 (FREE)" by UnitedPechoraRecords and "Low Poly Ump9"
# by AdamKokrito, both Sketchfab Standard). Their muzzles point along +z and +x, so
# they are turned; the scale is the real length (0.50 m and 0.69 m).
# name: (turn about Y in degrees, scale to metres, grip point after turning and scaling)
SMGS = {
    "wpn_p90": (180.0, 0.33, (0.0, 0.085, -0.110)),
    "wpn_ump9": (90.0, 0.137, (0.0, -0.065, 0.065)),
}

# Magazines that come out of the gun on a reload. Each is split into its own model,
# `<gun>_mag.glb`, with the same origin as the gun so it can sit exactly in its well,
# and left out of the gun's own model. Mesh node names (as they are in the baked file)
# pick the magazine. The AWM's magazine is part of one merged mesh, so it is cut out by
# where its triangles are: (min x, min y, min z, max x, max y, max z) in gun space.
# The shotgun has no magazine (shells go in through its loading port). The M4's magazine is its
# own `Magazine` node (44 triangles); it was missed before and stayed fixed in the gun.
MAGAZINE_NODES = {
    "wpn_m4": ["Magazine"],
    "wpn_m1911": ["Object_24"],
    "wpn_g19": ["Mag_Secondary_0"],
    "wpn_ak47": ["Cube.024_0"],
    "wpn_ump9": ["Mag_Secondary_0"],
    "wpn_p90": ["Object_131", "Object_133"],
}
MAGAZINE_BOXES = {
    "wpn_awm": (-1.0, -0.13, -0.20, 1.0, -0.07, -0.13),
}

MAX_METALLIC = 0.15
MIN_ROUGHNESS = 0.65


def read_glb(path):
    data = Path(path).read_bytes()
    magic, version, _ = struct.unpack_from("<4sII", data, 0)
    if magic != b"glTF" or version != 2:
        raise SystemExit(f"{path}: not a binary glTF 2.0 file")
    json_len, json_type = struct.unpack_from("<I4s", data, 12)
    if json_type != b"JSON":
        raise SystemExit(f"{path}: first chunk is not JSON")
    doc = json.loads(data[20 : 20 + json_len])
    rest = data[20 + json_len :]  # the BIN chunk (header included), kept as is
    return doc, rest


def write_glb(path, doc, rest):
    blob = json.dumps(doc, separators=(",", ":")).encode()
    blob += b" " * (-len(blob) % 4)
    total = 12 + 8 + len(blob) + len(rest)
    Path(path).write_bytes(
        struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(blob), b"JSON") + blob + rest
    )


def wrapper_matrix(turn_deg, scale, grip):
    c, s = math.cos(math.radians(turn_deg)), math.sin(math.radians(turn_deg))
    # glTF matrices are column-major. Columns 0-2 are the turned, scaled axes.
    return [
        c * scale, 0.0, -s * scale, 0.0,
        0.0, scale, 0.0, 0.0,
        s * scale, 0.0, c * scale, 0.0,
        -grip[0], -grip[1], -grip[2], 1.0,
    ]  # fmt: skip


def bake(source, name, turn_deg, scale, grip):
    doc, rest = read_glb(source)
    scene = doc["scenes"][doc.get("scene", 0)]
    doc["nodes"].append(
        {"name": "weapon_root", "matrix": wrapper_matrix(turn_deg, scale, grip), "children": list(scene["nodes"])}
    )
    scene["nodes"] = [len(doc["nodes"]) - 1]
    for ext in ("extensionsUsed", "extensionsRequired"):
        if ext in doc:
            doc[ext] = [e for e in doc[ext] if e != "KHR_materials_unlit"]
            if not doc[ext]:
                del doc[ext]
    for material in doc.get("materials", []):
        material.get("extensions", {}).pop("KHR_materials_unlit", None)
        if not material.get("extensions"):
            material.pop("extensions", None)
        pbr = material.setdefault("pbrMetallicRoughness", {})
        pbr["metallicFactor"] = min(pbr.get("metallicFactor", 1.0), MAX_METALLIC)
        pbr["roughnessFactor"] = max(pbr.get("roughnessFactor", 1.0), MIN_ROUGHNESS)
        material["doubleSided"] = False
    out = OUT_DIR / f"{name}.glb"
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    write_glb(out, doc, rest)
    print(f"{out.name}: {out.stat().st_size} bytes")


def bin_data(rest):
    (length,) = struct.unpack_from("<I", rest, 0)
    return bytearray(rest[8 : 8 + length])


def with_bin(data):
    data = bytearray(data) + b"\0" * (-len(data) % 4)
    return struct.pack("<I4s", len(data), b"BIN\0") + bytes(data)


def add_indices(doc, data, triangles):
    """Appends a u32 index list to the binary data and returns its accessor number."""
    while len(data) % 4:
        data.append(0)
    raw = struct.pack(f"<{len(triangles) * 3}I", *[i for t in triangles for i in t])
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(data), "byteLength": len(raw), "target": 34963})
    data += raw
    doc["accessors"].append(
        {"bufferView": len(doc["bufferViews"]) - 1, "componentType": 5125, "count": len(triangles) * 3, "type": "SCALAR"}
    )
    return len(doc["accessors"]) - 1


def world_matrix(doc, node):
    """Column-major product of the node's matrix and its parents' matrices (matrices only)."""
    parent = {c: i for i, n in enumerate(doc["nodes"]) for c in n.get("children", [])}
    result = [1.0, 0, 0, 0, 0, 1.0, 0, 0, 0, 0, 1.0, 0, 0, 0, 0, 1.0]
    while node is not None:
        m = doc["nodes"][node].get("matrix")
        if m is not None:
            result = matmul(m, result)
        node = parent.get(node)
    return result


def matmul(a, b):
    """a * b for column-major 4x4 matrices."""
    return [sum(a[k * 4 + r] * b[c * 4 + k] for k in range(4)) for c in range(4) for r in range(4)]


def split_magazine(name):
    """Writes `<name>.glb` without its magazine and `<name>_mag.glb` with only the magazine."""
    path = OUT_DIR / f"{name}.glb"
    doc, rest = read_glb(path)
    mag_doc = json.loads(json.dumps(doc))
    if name in MAGAZINE_NODES:
        wanted = set(MAGAZINE_NODES[name])
        found = [i for i, n in enumerate(doc["nodes"]) if n.get("name") in wanted and "mesh" in n]
        if not found:
            print(f"{name}: already split (or no magazine node)")
            return
        for i, node in enumerate(doc["nodes"]):
            if "mesh" in node and i in found:
                del node["mesh"]
        for i, node in enumerate(mag_doc["nodes"]):
            if "mesh" in node and i not in found:
                del node["mesh"]
        mag_rest = rest
    else:
        if (OUT_DIR / f"{name}_mag.glb").exists():
            # Cutting again would find no triangles left in the box and write an empty magazine.
            print(f"{name}: already split")
            return
        lo, hi = MAGAZINE_BOXES[name][:3], MAGAZINE_BOXES[name][3:]
        mesh_nodes = [i for i, n in enumerate(doc["nodes"]) if "mesh" in n]
        if len(mesh_nodes) != 1 or len(doc["meshes"][doc["nodes"][mesh_nodes[0]]["mesh"]]["primitives"]) != 1:
            print(f"{name}: already split (or not a single mesh)")
            return
        node = mesh_nodes[0]
        prim = doc["meshes"][doc["nodes"][node]["mesh"]]["primitives"][0]
        data = bin_data(rest)
        positions = read_accessor(doc, data, prim["attributes"]["POSITION"], "<3f")
        indices = read_accessor(doc, data, prim["indices"], None)
        matrix = world_matrix(doc, node)
        def world(p):
            return [sum(matrix[k * 4 + r] * (p[k] if k < 3 else 1.0) for k in range(4)) for r in range(3)]
        kept, taken = [], []
        for a, b, c in zip(indices[0::3], indices[1::3], indices[2::3]):
            centre = [sum(world(positions[i])[axis] for i in (a, b, c)) / 3 for axis in range(3)]
            inside = all(lo[axis] <= centre[axis] <= hi[axis] for axis in range(3))
            (taken if inside else kept).append((a, b, c))
        kept_accessor = add_indices(doc, data, kept)
        taken_accessor = add_indices(doc, data, taken)
        doc["buffers"][0]["byteLength"] = len(data)
        mag_doc = json.loads(json.dumps(doc))
        prim["indices"] = kept_accessor
        mag_doc["meshes"][doc["nodes"][node]["mesh"]]["primitives"][0]["indices"] = taken_accessor
        rest = with_bin(data)
        mag_rest = rest
    write_glb(path, doc, rest)
    write_glb(OUT_DIR / f"{name}_mag.glb", mag_doc, mag_rest)
    print(f"{name}.glb + {name}_mag.glb")


def read_accessor(doc, data, index, fmt):
    acc = doc["accessors"][index]
    view = doc["bufferViews"][acc["bufferView"]]
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    if fmt:
        size = struct.calcsize(fmt)
        stride = view.get("byteStride", size)
        return [struct.unpack_from(fmt, data, start + i * stride) for i in range(acc["count"])]
    code, width = {5121: ("B", 1), 5123: ("H", 2), 5125: ("I", 4)}[acc["componentType"]]
    return list(struct.unpack_from(f"<{acc['count']}{code}", data, start))


def main(args):
    if args == ["--split"]:
        for name in [*MAGAZINE_NODES, *MAGAZINE_BOXES]:
            split_magazine(name)
        return
    if len(args) == 2 and args[0] == "--aligned":
        for stem, (name, grip) in ALIGNED.items():
            bake(Path(args[1]) / f"{stem}.glb", name, 0.0, 1.0, grip)
        return
    if len(args) == 3 and args[0] == "--smg":
        for source, (name, (turn, scale, grip)) in zip(args[1:], SMGS.items()):
            bake(source, name, turn, scale, grip)
        return
    if len(args) != len(GUNS):
        raise SystemExit(__doc__)
    for source, (name, (turn, scale, grip)) in zip(args, GUNS.items()):
        bake(source, name, turn, scale, grip)


if __name__ == "__main__":
    main(sys.argv[1:])
