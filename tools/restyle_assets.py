#!/usr/bin/env python3
"""Gives the kit houses, shops and farmhouse weathered materials and see-through windows, rebuilds
the apartment blocks, gives the tyres a rubber colour and the cars their textures.

    python tools/restyle_assets.py

Run after every map export, after `fix_buildings.py`. Safe to run twice. Outer walls and
doorways are not moved, so the colliders in `map_solids.csv` still match.
Textures are in `tools/restyle/`, the car UVs come from `assets/models/props/rusty_cars.glb`.
"""

import copy
import zlib
from pathlib import Path

import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

import fix_buildings
from glb_edit import Glb, box_mesh, compact, cut_rectangle

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "crates" / "zs_game" / "assets" / "models"
KIT = MODELS / "map" / "map_kit.glb"
CARS = MODELS / "props" / "rusty_cars.glb"
TEXTURES = Path(__file__).resolve().parent / "restyle"
TEST_HOUSE = MODELS / "props" / "house_r2.glb"

# Apartment block: wall material
BLOCKS = {"building 1_building 1 side_0.001": "brick",
          "building 4_building 4 side_0.001": "plaster_green",
          "building 5_building 5.side_0.001": "plaster_cream"}
# The farmhouse's windows: (wall axis, where the wall stands, from, to along it, sill, top)
FARM_OPENINGS = (
    (2, 3.81, -2.47, -1.59, -4.08, -2.78), (2, 3.81, 3.03, 3.91, -4.08, -2.78),      # front
    (0, 4.71, -2.33, -1.45, -4.15, -2.85), (0, 4.71, 1.25, 2.13, -4.15, -2.85),      # right
    (2, -3.81, -2.20, -1.30, -4.05, -2.90), (2, -3.81, 2.20, 3.10, -4.05, -2.90),    # back
    (2, 3.30, -7.90, -7.00, -4.05, -2.90), (2, 3.30, -6.00, -5.10, -4.05, -2.90),    # wing, front
    (0, -9.15, -1.30, -0.40, -4.05, -2.90), (0, -9.15, 0.50, 1.40, -4.05, -2.90),    # wing, side
    (2, -3.30, -7.00, -6.00, -4.05, -2.90),                                          # wing, back
)

# house: (walls, roof)
HOUSES = {
    "R2_A_10x5_shed_slab": ("plaster_cream", "roof_rust"),
    "R2_B_10x5_flat_slab": ("brick", "roof_flat"),
    "R2_C_10x10_gable_slab": ("wood", "roof_rust"),
    "R2_D_10x10_steep_slab": ("plaster_green", "roof_shingle"),
    "R2_E_15x10_gable_slab": ("brick", "roof_shingle"),
    "R2_F_15x5_shed_slab": ("wood", "roof_rust"),
    "R3_A_10x5_shop_slab": ("brick", "roof_flat"),
    "R3_B_10x10_shop_slab": ("plaster_cream", "roof_flat"),
}
# rusty_cars node prefix for each kit car
CAR_SOURCE = {"Car_A": "Cube_", "Car_B": "Cube.001_"}


def add_image(kit, data, name):
    while len(kit.bin) % 4:
        kit.bin.append(0)
    kit.doc["bufferViews"].append({"buffer": 0, "byteOffset": len(kit.bin), "byteLength": len(data)})
    kit.bin.extend(data)
    kit.doc.setdefault("images", []).append(
        {"bufferView": len(kit.doc["bufferViews"]) - 1, "mimeType": "image/png", "name": name})
    kit.doc.setdefault("samplers", []).append({"wrapS": 10497, "wrapT": 10497, "magFilter": 9728, "minFilter": 9729})
    kit.doc.setdefault("textures", []).append({"source": len(kit.doc["images"]) - 1, "sampler": len(kit.doc["samplers"]) - 1})
    return len(kit.doc["textures"]) - 1


def own_material(kit, name):
    """The index of the material made from `tools/restyle/<name>.png`, added if it is not there yet."""
    full = "RD_" + name
    for i, m in enumerate(kit.doc["materials"]):
        if m.get("name") == full:
            return i
    texture = add_image(kit, (TEXTURES / f"{name}.png").read_bytes(), full)
    kit.doc["materials"].append({"name": full, "doubleSided": True, "pbrMetallicRoughness": {
        "baseColorTexture": {"index": texture}, "metallicFactor": 0.0, "roughnessFactor": 0.95}})
    return len(kit.doc["materials"]) - 1


def mesh_of(kit, name):
    return kit.doc["meshes"][kit.doc["nodes"][kit.node(name)]["mesh"]]


def box_uv(pos, nrm):
    """World-scale texture coordinates per triangle: 2.5 m across, one storey (3 m) up."""
    uv = np.zeros((len(pos), 2))
    for i in range(0, len(pos), 3):
        p = pos[i:i + 3]
        n = np.abs(np.cross(p[1] - p[0], p[2] - p[0]))
        if n[1] >= max(n[0], n[2]):
            u, v = (0, 2) if n[2] >= n[0] else (2, 0)
            uv[i:i + 3] = np.stack([p[:, u], p[:, v]], 1) / 2.5
        else:
            uv[i:i + 3] = np.stack([p[:, 2 if n[0] > n[2] else 0] / 2.5, -p[:, 1] / 3.0], 1)
    return uv


def windows(glass):
    """Bounding box of every pane: glass triangles (n, 3, 3) joined where they share a corner."""
    keys = np.round(glass.reshape(-1, 3), 2)
    _, ids = np.unique(keys, axis=0, return_inverse=True)
    ids = ids.reshape(-1, 3)
    a, b = ids[:, [0, 0]].ravel(), ids[:, [1, 2]].ravel()
    count = ids.max() + 1
    _, label = connected_components(coo_matrix((np.ones(len(a)), (a, b)), shape=(count, count)), directed=False)
    of_tri = label[ids[:, 0]]
    for k in np.unique(of_tri):
        pts = glass[of_tri == k].reshape(-1, 3)
        yield pts.min(0), pts.max(0)


def trim_boxes(glass, outer, seed):
    """Frames, a sill, a glazing bar and, on some windows, two boards, outside each window."""
    rng = np.random.default_rng(seed)
    boxes = []
    for lo, hi in windows(glass):
        size = hi - lo
        axis = 0 if size[0] < size[2] else 2          # the wall's normal
        along = 2 - axis
        mid = (lo[axis] + hi[axis]) / 2
        out = 1.0 if mid > 0 else -1.0
        face = outer[axis]
        if face - abs(mid) > 0.45 or size[1] < 0.3 or size[along] < 0.3:
            continue                                   # not a window in an outer wall

        def box(a0, a1, y0, y1, d0, d1):
            lo_, hi_ = [0.0, y0, 0.0], [0.0, y1, 0.0]
            lo_[along], hi_[along] = a0, a1
            lo_[axis], hi_[axis] = sorted((out * d0, out * d1))
            boxes.append((*lo_, *hi_))

        a0, a1, y0, y1 = lo[along], hi[along], lo[1], hi[1]
        d0, d1 = face - 0.02, face + 0.05
        box(a0 - 0.08, a0, y0, y1, d0, d1)
        box(a1, a1 + 0.08, y0, y1, d0, d1)
        box(a0 - 0.08, a1 + 0.08, y1, y1 + 0.09, d0, d1)
        box(a0 - 0.12, a1 + 0.12, y0 - 0.07, y0, d0, face + 0.11)
        box((a0 + a1) / 2 - 0.025, (a0 + a1) / 2 + 0.025, y0, y1, d0, face + 0.02)
        if rng.random() < 0.4:
            for share in (0.3, 0.68):
                y = y0 + (y1 - y0) * (share + rng.uniform(-0.06, 0.06))
                box(a0 - 0.14, a1 + 0.14, y - 0.07, y + 0.07, face + 0.05, face + 0.09)
    return boxes


def restyle_house(kit, name, walls, roof):
    mesh = mesh_of(kit, name)
    names = [kit.doc["materials"][p["material"]].get("name", "") for p in mesh["primitives"]]
    if any(n.startswith("RD_") for n in names):
        return False
    roof_from = 4.8 if name.startswith("R3_") else 2.2
    keep, parts, glass, wall_points = [], {}, [], []
    for prim, mat_name in zip(mesh["primitives"], names):
        attrs, tris = kit.primitive_arrays(prim)
        pos, nrm = attrs["POSITION"][tris], attrs["NORMAL"][tris]
        if mat_name in ("Glass", "BehindGlass"):
            keep.append(prim)
            if mat_name == "Glass":
                glass.append(pos)
            continue
        if mat_name == "Wall":
            wall_points.append(pos.reshape(-1, 3))
        for p, n in zip(pos, nrm):
            mid = p[:, 1].mean()
            face = np.cross(p[1] - p[0], p[2] - p[0])
            flat = abs(face[1]) > 0.5 * np.linalg.norm(face)
            if mat_name == "Black":
                kind = "trim"
            elif flat and mid > roof_from:
                kind = roof
            elif mid < 0.15:
                kind = "foundation"
            else:
                kind = walls
            parts.setdefault(kind, []).append((p, n))
    outer = np.abs(np.concatenate(wall_points)).max(0)
    pos, nrm, _, tris = box_mesh(trim_boxes(np.concatenate(glass), outer, zlib.crc32(name.encode())))
    parts.setdefault("trim", []).extend(zip(pos[tris], nrm[tris]))
    new = []
    for kind, faces in sorted(parts.items()):
        pos = np.concatenate([f[0] for f in faces])
        nrm = np.concatenate([f[1] for f in faces])
        prim = {"attributes": {}, "material": own_material(kit, kind)}
        kit.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": box_uv(pos, nrm)},
                          np.arange(len(pos)).reshape(-1, 3))
        new.append(prim)
    mesh["primitives"] = new + keep
    return True


def frame_boxes(lo, hi):
    """A frame and a cross round a flat pane, standing 6 cm off both sides of it."""
    axis = 0 if hi[0] - lo[0] < hi[2] - lo[2] else 2
    along = 2 - axis

    def box(a0, a1, y0, y1):
        low, high = np.array(lo, float), np.array(hi, float)
        low[axis], high[axis] = lo[axis] - 0.06, hi[axis] + 0.06
        low[along], high[along], low[1], high[1] = a0, a1, y0, y1
        return (*low, *high)

    a0, a1, y0, y1 = lo[along], hi[along], lo[1], hi[1]
    am, ym = (a0 + a1) / 2, (y0 + y1) / 2
    return [box(a0 - 0.09, a0, y0 - 0.09, y1 + 0.09), box(a1, a1 + 0.09, y0 - 0.09, y1 + 0.09),
            box(a0, a1, y0 - 0.09, y0), box(a0, a1, y1, y1 + 0.09),
            box(am - 0.03, am + 0.03, y0, y1), box(a0, a1, ym - 0.03, ym + 0.03)]


def cut_opening(kit, mesh, axis, plane, a0, a1, y0, y1, depth):
    """Cuts a hole through every wall face of `mesh` within `depth` of the wall at `plane`.
    Frames and glass are left alone. Returns the area removed."""
    along, removed = 2 - axis, 0.0
    for prim in mesh["primitives"]:
        if kit.doc["materials"][prim["material"]].get("name") in ("Glass", "RD_trim"):
            continue
        attrs, tris = kit.primitive_arrays(prim)

        def facing(pos):
            n = np.cross(pos[1] - pos[0], pos[2] - pos[0])
            return abs(n[axis]) > 0.7 * np.linalg.norm(n) and abs(pos[:, axis].mean() - plane) <= depth

        attrs, tris, area = cut_rectangle(attrs, tris, (along, 1), (a0, y0), (a1, y1), facing)
        if area > 1e-6:
            kit.set_primitive(prim, attrs, tris)
            removed += area
    return removed


def add_faces(kit, mesh, material, boxes):
    pos, nrm, _, tris = box_mesh(boxes)
    pos, nrm = pos[tris].reshape(-1, 3), nrm[tris].reshape(-1, 3)
    prim = {"attributes": {}, "material": material}
    kit.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": box_uv(pos, nrm)},
                      np.arange(len(pos)).reshape(-1, 3))
    mesh["primitives"].append(prim)


def clear_glass(kit):
    """Makes the kit's `Glass` material see-through and returns its index."""
    for i, m in enumerate(kit.doc["materials"]):
        if m.get("name") == "Glass":
            m.clear()
            m.update(name="Glass", doubleSided=True, alphaMode="BLEND", pbrMetallicRoughness={
                "baseColorFactor": [0.10, 0.17, 0.22, 0.25], "metallicFactor": 0.0, "roughnessFactor": 0.15})
            return i
    raise KeyError("Glass")


def open_windows(kit, name):
    """Takes away the dark backing behind each pane, cuts the wall there and clears the glass."""
    mesh = mesh_of(kit, name)
    names = [kit.doc["materials"][p["material"]].get("name") for p in mesh["primitives"]]
    if "BehindGlass" not in names:
        return False
    mesh["primitives"] = [p for p, n in zip(mesh["primitives"], names) if n != "BehindGlass"]
    glass = []
    for prim, n in zip(mesh["primitives"], [n for n in names if n != "BehindGlass"]):
        if n == "Glass":
            attrs, tris = kit.primitive_arrays(prim)
            glass.append(attrs["POSITION"][tris])
    clear_glass(kit)
    reveals = []
    for lo, hi in windows(np.concatenate(glass)):
        axis = 0 if hi[0] - lo[0] < hi[2] - lo[2] else 2
        along, plane = 2 - axis, (lo[axis] + hi[axis]) / 2
        a0, a1, y0, y1 = lo[along], hi[along], lo[1], hi[1]
        if y1 - y0 < 0.3 or a1 - a0 < 0.3:
            continue
        if cut_opening(kit, mesh, axis, plane, a0, a1, y0, y1, 0.25) == 0:
            raise SystemExit(f"{name}: no wall to open behind the window at {lo}")
        # Line the hole, from the glass to the inside face of the wall.
        inward = -np.sign(plane)
        d0, d1 = sorted((plane, plane + inward * 0.15))
        for b0, b1, c0, c1 in ((a0 - 0.02, a0, y0, y1), (a1, a1 + 0.02, y0, y1),
                               (a0, a1, y0 - 0.02, y0), (a0, a1, y1, y1 + 0.02)):
            low, high = [0.0, c0, 0.0], [0.0, c1, 0.0]
            low[along], high[along], low[axis], high[axis] = b0, b1, d0, d1
            reveals.append((*low, *high))
    add_faces(kit, mesh, own_material(kit, "trim"), reveals)
    return True


def wall_cells(a0, a1, y0, y1, holes):
    """The rectangle a0..a1 by y0..y1 as smaller ones that leave the `holes` (a0, a1, y0, y1) open."""
    xs = sorted({a0, a1, *(v for h in holes for v in h[:2] if a0 < v < a1)})
    ys = sorted({y0, y1, *(v for h in holes for v in h[2:] if y0 < v < y1)})
    for x0, x1 in zip(xs, xs[1:]):
        for b0, b1 in zip(ys, ys[1:]):
            mx, my = (x0 + x1) / 2, (b0 + b1) / 2
            if not any(h[0] < mx < h[1] and h[2] < my < h[3] for h in holes):
                yield x0, x1, b0, b1


assert list(wall_cells(0, 2, 0, 1, [(0.5, 1, -1, 3)])) == [(0, 0.5, 0, 1), (1, 2, 0, 1)], "wall_cells"


def build_block(kit, name, walls):
    """Replaces an apartment block with our own walls, windows you can see through, ledges and roof.

    The size, the doorway and the inside faces of the walls are the ones `fix_buildings.py` made
    the colliders from, so they still match."""
    mesh = mesh_of(kit, name)
    if "Glass" in [kit.doc["materials"][p["material"]].get("name") for p in mesh["primitives"]]:
        return False
    spec = fix_buildings.APARTMENTS[name]
    _, _, _, _, (ix0, ix1, iz0, iz1), (sx0, sx1, _, sz1) = fix_buildings.apartment_layout(kit, name, spec)
    verts = fix_buildings.mesh_triangles(kit, name).reshape(-1, 3)
    lo, hi = verts.min(0), verts.max(0)
    ground, (under, upper), roof, top = spec["ground"], spec["upper"], spec["roof"], hi[1]
    d0, d1, _ = spec["door"]
    door_top = spec["door_top"]
    parts = {k: [] for k in (walls, "foundation", "trim", "wood", "roof_flat", "Glass")}
    rng = np.random.default_rng(zlib.crc32(name.encode()))
    # (wall normal axis, inside face, outside face, along from, along to)
    faces = ((2, iz1, hi[2] - 0.12, lo[0] + 0.12, hi[0] - 0.12), (2, iz0, lo[2] + 0.12, lo[0] + 0.12, hi[0] - 0.12),
             (0, ix1, hi[0] - 0.12, iz0, iz1), (0, ix0, lo[0] + 0.12, iz0, iz1))
    for number, (axis, inside, outside, a0, a1) in enumerate(faces):
        along = 2 - axis
        out = np.sign(outside - inside)

        def box(b0, b1, y0, y1, d_from, d_to):
            low, high = [0.0, y0, 0.0], [0.0, y1, 0.0]
            low[along], high[along] = b0, b1
            low[axis], high[axis] = sorted((d_from, d_to))
            return (*low, *high)

        holes = []
        step = (a1 - a0) / 4
        for i in range(4):
            mid = a0 + step * (i + 0.5)
            for floor in (ground, upper):
                hole = (mid - 0.55, mid + 0.55, floor + 0.9, floor + 2.3)
                if number == 0 and floor == ground and hole[0] < d1 + 0.2 and hole[1] > d0 - 0.2:
                    continue
                holes.append(hole)
        door = [(d0, d1, -0.05, door_top)] if number == 0 else []
        parts[walls] += [box(*cell, inside, outside) for cell in wall_cells(a0, a1, -0.05, roof, holes + door)]
        for h0, h1, y0, y1 in holes:
            pane = box(h0, h1, y0, y1, outside - out * 0.11, outside - out * 0.10)
            parts["Glass"].append(pane)
            parts["wood"] += frame_boxes(pane[:3], pane[3:])
            parts["trim"].append(box(h0 - 0.12, h1 + 0.12, y0 - 0.1, y0, outside - out * 0.05, outside + out * 0.1))
            if rng.random() < 0.3:                      # boarded up
                for share in (0.28, 0.66):
                    y = y0 + (y1 - y0) * (share + rng.uniform(-0.05, 0.05))
                    parts["wood"].append(box(h0 - 0.15, h1 + 0.15, y - 0.08, y + 0.08, outside, outside + out * 0.05))
        for material, y0, y1, depth in (("foundation", -0.05, 0.45, 0.08), ("trim", upper - 0.1, upper + 0.1, 0.07),
                                        ("foundation", roof - 0.15, top, 0.12)):
            parts[material] += [box(*cell, outside, outside + out * depth)
                                for cell in wall_cells(a0, a1, y0, y1, door)]
    parts["roof_flat"].append((lo[0] + 0.1, roof, lo[2] + 0.1, hi[0] - 0.1, top - 0.05, hi[2] - 0.1))
    if spec["plate"]:       # this block's floors were part of its old mesh
        parts["roof_flat"] += [(ix0, -0.05, iz0, ix1, ground, iz1),
                               (ix0, under, sz1 + 0.1, ix1, upper, iz1),
                               (sx1, under, iz0, ix1, upper, sz1 + 0.1),
                               (ix0, under, iz0, sx0, upper, sz1 + 0.1)]
    mesh["primitives"] = []
    for material, boxes in parts.items():
        add_faces(kit, mesh, clear_glass(kit) if material == "Glass" else own_material(kit, material), boxes)
    return True


def restyle_farmhouse(kit, name="house_Material_0"):
    """Plaster walls, dark timbers, shingles and windows you can see through."""
    mesh = mesh_of(kit, name)
    if kit.doc["materials"][mesh["primitives"][0]["material"]]["name"].startswith("RD_"):
        return False
    parts = {}
    for prim in mesh["primitives"]:
        attrs, tris = kit.primitive_arrays(prim)
        ground = attrs["POSITION"][:, 1].min()
        for tri in tris:
            p, n = attrs["POSITION"][tri], attrs["NORMAL"][tri]
            face = np.cross(p[1] - p[0], p[2] - p[0])
            area = np.linalg.norm(face)
            thin = area / max(np.linalg.norm(p[[1, 2, 0]] - p, axis=1).max(), 1e-9) < 0.25
            up = abs(face[1]) / max(area, 1e-9)
            if up > 0.3 and p[:, 1].mean() > ground + 0.3:
                kind = "roof_shingle"
            elif up > 0.95:
                kind = "foundation"
            elif thin:
                kind = "trim"
            else:
                kind = "plaster_cream"
            parts.setdefault(kind, []).append((p, n))
    mesh["primitives"] = []
    for kind, faces in sorted(parts.items()):
        pos = np.concatenate([f[0] for f in faces])
        nrm = np.concatenate([f[1] for f in faces])
        prim = {"attributes": {}, "material": own_material(kit, kind)}
        kit.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": box_uv(pos, nrm)},
                          np.arange(len(pos)).reshape(-1, 3))
        mesh["primitives"].append(prim)
    panes, frames = [], []
    for axis, plane, a0, a1, y0, y1 in FARM_OPENINGS:
        if cut_opening(kit, mesh, axis, plane, a0, a1, y0, y1, 0.15) == 0:
            raise SystemExit(f"farmhouse: no wall at {plane} to put a window in")
        lo, hi = [0.0, y0, 0.0], [0.0, y1, 0.0]
        lo[2 - axis], hi[2 - axis], lo[axis], hi[axis] = a0, a1, plane - 0.005, plane + 0.005
        panes.append((*lo, *hi))
        frames += frame_boxes(lo, hi)
    add_faces(kit, mesh, own_material(kit, "wood"), frames)
    add_faces(kit, mesh, clear_glass(kit), panes)
    return True


def flat_material(kit, name, colour, roughness):
    for i, m in enumerate(kit.doc["materials"]):
        if m.get("name") == name:
            return i
    kit.doc["materials"].append({"name": name, "doubleSided": True, "pbrMetallicRoughness": {
        "baseColorFactor": [*colour, 1.0], "metallicFactor": 0.0, "roughnessFactor": roughness}})
    return len(kit.doc["materials"]) - 1


def restyle_tyres(kit):
    mesh = mesh_of(kit, "Deb_tires")
    if kit.doc["materials"][mesh["primitives"][0]["material"]]["name"] == "RD_rubber":
        return False
    for prim in mesh["primitives"]:
        prim["material"] = flat_material(kit, "RD_rubber", (0.012, 0.012, 0.013), 0.9)
    return True


def prune(glb):
    """Drops the materials, textures and images nothing points at any more, so the pictures the
    models came with are not left inside the file."""
    doc = glb.doc
    used = sorted({p["material"] for m in doc["meshes"] for p in m["primitives"] if "material" in p})
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            if "material" in prim:
                prim["material"] = used.index(prim["material"])
    doc["materials"] = [doc["materials"][i] for i in used]

    def refs(value):
        if isinstance(value, dict):
            for key, inner in value.items():
                if key.endswith("Texture"):
                    yield inner
                else:
                    yield from refs(inner)

    slots = [r for m in doc["materials"] for r in refs(m)]
    textures = sorted({r["index"] for r in slots})
    for r in slots:
        r["index"] = textures.index(r["index"])
    doc["textures"] = [doc["textures"][i] for i in textures] if textures else []
    images = sorted({t["source"] for t in doc["textures"]})
    for t in doc["textures"]:
        t["source"] = images.index(t["source"])
    doc["images"] = [doc["images"][i] for i in images] if images else []
    for key in ("textures", "images"):
        if not doc[key]:
            del doc[key]
    compact(glb)
    assert all(m.get("name", "").startswith(("RD_", "Veg_")) or "Texture" not in str(m)
               for m in doc["materials"]), "a picture from a downloaded pack is still in the file"


def node_matrices(doc):
    world = {}

    def walk(i, parent):
        node = doc["nodes"][i]
        local = np.array(node["matrix"]).reshape(4, 4).T if "matrix" in node else np.eye(4)
        world[i] = parent @ local
        for child in node.get("children", []):
            walk(child, world[i])

    for root in doc["scenes"][doc.get("scene", 0)]["nodes"]:
        walk(root, np.eye(4))
    return world


def restyle_car(kit, cars, name, prefix):
    mesh = mesh_of(kit, name)
    if all("TEXCOORD_0" in p["attributes"] for p in mesh["primitives"]):
        return False
    old = np.concatenate([kit.primitive_arrays(p)[0]["POSITION"] for p in mesh["primitives"]])
    world = node_matrices(cars.doc)
    pieces = []
    for i, node in enumerate(cars.doc["nodes"]):
        if "mesh" not in node or not node["name"].startswith(prefix):
            continue
        for prim in cars.doc["meshes"][node["mesh"]]["primitives"]:
            attrs, tris = cars.primitive_arrays(prim)
            m = world[i][:3, :3]
            nrm = attrs["NORMAL"] @ np.linalg.inv(m)
            pieces.append((attrs["POSITION"] @ m.T + world[i][:3, 3],
                           nrm / np.maximum(np.linalg.norm(nrm, axis=1, keepdims=True), 1e-9),
                           attrs["TEXCOORD_0"], tris, prim["material"]))
    new_all = np.concatenate([p[0] for p in pieces])
    # Stretch onto the old car's box, so it keeps its footprint and collider.
    lo, hi, old_lo, old_hi = new_all.min(0), new_all.max(0), old.min(0), old.max(0)
    scale = (old_hi - old_lo) / (hi - lo)
    if scale.max() / scale.min() > 1.05:
        raise SystemExit(f"{name}: {prefix} is not the same shape as the car it replaces")
    prims = []
    for pos, nrm, uv, tris, source in pieces:
        m = cars.doc["materials"][source]
        prim = {"attributes": {}, "material": own_material(kit, "car_" + m["name"])}
        kit.set_primitive(prim, {"POSITION": (pos - lo) * scale + old_lo, "NORMAL": nrm, "TEXCOORD_0": uv}, tris)
        prims.append(prim)
    mesh["primitives"] = prims
    return True


def main():
    kit, cars = Glb(KIT), Glb(CARS)
    done = [n for n, (w, r) in HOUSES.items() if restyle_house(kit, n, w, r)]
    done += [n for n, p in CAR_SOURCE.items() if restyle_car(kit, cars, n, p)]
    done += [n.split("_")[0] for n, w in BLOCKS.items() if build_block(kit, n, w)]
    for mat in kit.doc["materials"]:           # the floors and stairs inside the blocks
        if mat.get("name") == "concrete":
            mat.update(copy.deepcopy(kit.doc["materials"][own_material(kit, "roof_flat")]), name="RD_concrete")
            done.append("concrete")
    done += [f"{n} windows" for n in HOUSES if open_windows(kit, n)]
    done += ["farmhouse"] if restyle_farmhouse(kit) else []
    done += ["tyres"] if restyle_tyres(kit) else []
    if done:
        prune(kit)
        kit.save(KIT)
    test = Glb(TEST_HOUSE)
    changed = restyle_house(test, "R2_A_10x5_shed", "plaster_cream", "roof_rust")
    if open_windows(test, "R2_A_10x5_shed") or changed:
        prune(test)
        test.save(TEST_HOUSE)
        done.append("test-room house")
    print(f"restyled {len(done)}: {', '.join(done) or 'nothing to do'}")


if __name__ == "__main__":
    main()
