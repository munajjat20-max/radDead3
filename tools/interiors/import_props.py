#!/usr/bin/env python3
"""Turns the downloads of `target/asset_downloads` (list and licences: docs/interiors/ASSETS.md) into
`tools/map_export/props/<name>.npz` for `Furnish.mesh`: `pos` (n, 3, 3) in metres, y up, the front toward
+v, the origin at the middle of the foot; `colour` (n, 3, 3) as `world_kit.tint` gives it.

    python tools/interiors/import_props.py [name ...]

Downloads are only parsed (glb, or obj and mtl out of a zip), never run. No model is decimated: one
over `LIMIT` triangles is an error.
"""
import io
import sys
import zipfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from glb_edit import Glb    # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SOURCES, PROPS = ROOT / "target" / "asset_downloads", ROOT / "tools" / "map_export" / "props"
LIMIT = 600
KENNEY = "kenney_furniture_kit/kenney_furniturePack.zip"

# name: (source file, model inside a zip, axis measured, its size in metres, quarter turns to face +v)
MODELS = {
    "dryer_home": (KENNEY, "dryer", 1, 1.05, 2),
    "stove": (KENNEY, "kitchenStoveElectric", 0, 0.8, 2),
    "fridge": (KENNEY, "kitchenFridge", 1, 1.9, 2),
    "fridge_small": (KENNEY, "kitchenFridgeSmall", 1, 1.25, 2),
    "microwave": (KENNEY, "kitchenMicrowave", 0, 0.5, 2),
    "coffee_machine": (KENNEY, "kitchenCoffeeMachine", 1, 0.36, 2),
    "basin": (KENNEY, "bathroomSink", 1, 1.0, 2),
    "toilet": (KENNEY, "toilet", 1, 0.8, 2),
    "bear": (KENNEY, "bear", 1, 0.34, 2),
    "books": (KENNEY, "books", 0, 0.3, 2),
    "carton": (KENNEY, "cardboardBoxClosed", 0, 0.45, 2),
    "carton_open": (KENNEY, "cardboardBoxOpen", 2, 0.45, 2),
    "computer_screen": (KENNEY, "computerScreen", 0, 0.5, 2),
    "laptop": (KENNEY, "laptop", 0, 0.36, 2),
    "television_old": (KENNEY, "televisionVintage", 0, 0.6, 2),
    "radio": (KENNEY, "radio", 0, 0.4, 2),
    "bin": (KENNEY, "trashcan", 1, 0.62, 2),
    "plant": (KENNEY, "pottedPlant", 1, 1.2, 2),
    "coat_stand": (KENNEY, "coatRackStanding", 1, 1.75, 2),
    "lamp_floor": (KENNEY, "lampSquareFloor", 1, 1.6, 2),
    "lamp_table": (KENNEY, "lampSquareTable", 1, 0.5, 2),
    "sofa": (KENNEY, "loungeSofa", 0, 1.9, 2),
    "armchair": (KENNEY, "loungeChair", 0, 0.95, 2),
    "chair_padded": (KENNEY, "chairCushion", 1, 0.9, 2),
    "drawers": (KENNEY, "sideTableDrawers", 0, 1.1, 2),
    "kitchen_unit": (KENNEY, "kitchenCabinet", 0, 0.8, 2),
    "kitchen_sink": (KENNEY, "kitchenSink", 0, 0.8, 2),
    "kitchen_wall_unit": (KENNEY, "kitchenCabinetUpper", 0, 0.8, 2),
    "bookcase_open": (KENNEY, "bookcaseOpen", 1, 1.8, 2),
    "bed_single": (KENNEY, "bedSingle", 2, 2.05, 2),
    "bed_double": (KENNEY, "bedDouble", 2, 2.05, 2),
    "bathtub": (KENNEY, "bathtub", 0, 1.6, 2),
    "coffee_table": (KENNEY, "tableCoffee", 0, 1.1, 0),
    "desk": (KENNEY, "desk", 0, 1.4, 2),
    "locker": ("locker/locker.glb", None, 1, 1.8, 3),
    "storage_shelf": ("storage_shelf/storage_shelf.glb", None, 1, 1.8, 0),
    "toolbox": ("toolbox/toolbox.glb", None, 0, 0.5, 1),
    "generator": ("generator/generator.glb", None, 0, 2.5, 0),
    "concrete_barrier": ("concrete_barrier/concrete_barrier.glb", None, 0, 2.0, 0),
    "pallet": ("wooden_pallet/wooden_pallet.glb", None, 0, 1.2, 0),
}


def shade(linear, faded):
    """`world_kit.tint` for linear colours, kept off pure white and pure black. `faded`: for toy-like paint."""
    c = np.asarray(linear, float) / 0.45
    grey = c @ (0.21, 0.72, 0.07)
    own = 0.4 if faded else 0.66
    return np.clip((c * own + grey[..., None] * (1 - own)) * (0.62 if faded else 1), 0.05, 1.35)


def to_linear(s):
    s = np.asarray(s, float)
    return np.where(s <= 0.04045, s / 12.92, ((s + 0.055) / 1.055) ** 2.4)


def local(node):
    """A node's own 4 x 4 transform."""
    if "matrix" in node:
        return np.array(node["matrix"], float).reshape(4, 4).T
    x, y, z, w = node.get("rotation", (0, 0, 0, 1))
    turn = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                     [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                     [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
    out = np.eye(4)
    out[:3, :3], out[:3, 3] = turn * node.get("scale", (1, 1, 1)), node.get("translation", (0, 0, 0))
    return out


def read_glb(path):
    g = Glb(path)
    doc, pos, tones, pictures = g.doc, [], [], {}

    def picture(index):
        if index not in pictures:
            view = doc["bufferViews"][doc["images"][doc["textures"][index]["source"]]["bufferView"]]
            data = bytes(g.bin[view.get("byteOffset", 0):][:view["byteLength"]])
            image = Image.open(io.BytesIO(data)).convert("RGB").resize((256, 256), Image.BOX)
            pictures[index] = to_linear(np.asarray(image.filter(ImageFilter.GaussianBlur(3)), float) / 255)
        return pictures[index]

    def visit(index, above):
        node = doc["nodes"][index]
        here = above @ local(node)
        for prim in doc["meshes"][node["mesh"]]["primitives"] if "mesh" in node else ():
            p = g.read(prim["attributes"]["POSITION"])
            order = g.read(prim["indices"]).ravel() if "indices" in prim else np.arange(len(p))
            t = (p @ here[:3, :3].T + here[:3, 3])[order].reshape(-1, 3, 3)
            if np.linalg.det(here[:3, :3]) < 0:
                order, t = order.reshape(-1, 3)[:, ::-1].ravel(), t[:, ::-1]
            look = doc["materials"][prim["material"]].get("pbrMetallicRoughness", {}) if "material" in prim else {}
            c = np.tile(np.array(look.get("baseColorFactor", (1, 1, 1, 1))[:3], float), (*t.shape[:2], 1))
            if "baseColorTexture" in look:
                uv = g.read(prim["attributes"]["TEXCOORD_0"])[order].reshape(-1, 3, 2)
                uv = uv * 0.6 + uv.mean(1, keepdims=True) * 0.4    # off the seams
                at = np.floor((uv % 1) * 256).astype(int) % 256
                c = c * picture(look["baseColorTexture"]["index"])[at[..., 1], at[..., 0]]
            pos.append(t)
            tones.append(c)
        for child in node.get("children", ()):
            visit(child, here)

    for root in doc["scenes"][doc.get("scene", 0)]["nodes"]:
        visit(root, np.eye(4))
    return np.concatenate(pos), np.concatenate(tones)


def read_obj(path, name):
    with zipfile.ZipFile(path) as z:
        obj, mtl = (z.read(f"Models/{name}.{kind}").decode() for kind in ("obj", "mtl"))
    paints, points, pos, tones, now = {}, [], [], [], None
    for line in mtl.splitlines():
        key, *rest = line.split() or [""]
        if key == "newmtl":
            now = rest[0]
        elif key == "Kd":
            paints[now] = to_linear([float(x) for x in rest])
    for line in obj.splitlines():
        key, *rest = line.split() or [""]
        if key == "v":
            points.append([float(x) for x in rest[:3]])
        elif key == "usemtl":
            now = rest[0]
        elif key == "f":
            ring = [points[k - 1 if k > 0 else k] for k in (int(r.split("/")[0]) for r in rest)]
            for k in range(1, len(ring) - 1):
                pos.append((ring[0], ring[k], ring[k + 1]))
                tones.append([paints[now]] * 3)
    return np.array(pos, float), np.array(tones, float)


def convert(name):
    source, inner, axis, size, quarters = MODELS[name]
    path = SOURCES / source
    pos, colour = read_obj(path, inner) if inner else read_glb(path)
    area = np.linalg.norm(np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0]), axis=1)
    pos, colour = pos[area > 1e-9 * np.ptp(pos) ** 2], colour[area > 1e-9 * np.ptp(pos) ** 2]
    assert len(pos) <= LIMIT, f"{name}: {len(pos)} triangles"
    for _ in range(quarters):
        pos = np.stack([pos[..., 2], pos[..., 1], -pos[..., 0]], -1)
    low, high = pos.reshape(-1, 3).min(0), pos.reshape(-1, 3).max(0)
    pos = (pos - ((low[0] + high[0]) / 2, low[1], (low[2] + high[2]) / 2)) * size / (high - low)[axis]
    assert np.isfinite(pos).all() and np.ptp(pos.reshape(-1, 3), 0).max() < 8
    np.savez_compressed(PROPS / f"{name}.npz", pos=pos.astype(np.float32), colour=shade(colour, source == KENNEY or name in ("toolbox", "storage_shelf")).astype(np.float32))
    print(f"{name:18} {len(pos):4} triangles  {' x '.join(f'{x:.2f}' for x in np.ptp(pos.reshape(-1, 3), 0))} m  {source}")


if __name__ == "__main__":
    PROPS.mkdir(parents=True, exist_ok=True)
    for wanted in sys.argv[1:] or MODELS:
        convert(wanted)
