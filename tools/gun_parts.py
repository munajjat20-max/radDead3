#!/usr/bin/env python3
"""Cuts the moving parts of each gun into their own nodes and gives the AK its missing sights.

    python tools/gun_parts.py

Run after `tools/prepare_weapons.py` or `tools/replace_guns.py`. The models already hold each
part as a loose piece, so nothing is remodelled: the piece's triangles go to a mesh of their own
on a node with no transform beside the body. Moving that node (metres, muzzle toward -z) moves
the part. A gun that already has its parts is left alone.

The M4's magazine was once cut out with a saw-toothed edge, half of it left on the gun: those
triangles go back to the magazine and the gun gets a clean magazine well. The AK came with a front sight guard but no post, and no rear sight: both are added here, from
the colours of its own texture. `tools/sight_line.py` holds the resulting sight points.

Last, every gun gets soft shading baked into its corners (dark where parts meet and in hollows),
so its flat palette colours read as a made thing at no cost in textures or draws, and the M4's
light grey plastic becomes dark gunmetal and black polymer. Needs Pillow.
"""

import io
from pathlib import Path

import numpy as np
from PIL import Image

from glb_edit import Glb, compact
from replace_guns import DARK, OUT, box, join, prism, world_matrix

# gun: {node: boxes (low, high) in gun space}; a loose piece wholly in one of the boxes is in the part.
PARTS = {
    "wpn_m1911": {"part_slide": [((-0.020, 0.029, -0.180), (0.020, 0.073, 0.030))],
                  "part_trigger": [((-0.005, 0.003, -0.060), (0.005, 0.030, -0.040))]},
    "wpn_g19": {"part_slide": [((-0.013, 0.0385, -0.151), (0.013, 0.073, 0.036))],
                "part_trigger": [((-0.003, 0.007, -0.034), (0.003, 0.025, -0.023))]},
    "wpn_ak47": {"part_trigger": [((-0.005, 0.001, -0.013), (0.001, 0.012, -0.006))]},
    "wpn_m4": {"part_trigger": [((-0.004, -0.009, -0.119), (0.004, 0.024, -0.099))]},
    "wpn_shotgun": {"part_pump": [((-0.020, -0.030, -0.506), (0.020, 0.008, -0.328))],
                    "part_trigger": [((-0.003, -0.048, -0.121), (0.003, -0.022, -0.103))]},
    "wpn_awm": {"part_bolt": [((-0.009, 0.005, -0.143), (0.032, 0.021, -0.053))],
                "part_trigger": [((-0.012, -0.071, -0.069), (0.000, -0.033, -0.049))]},
    # `make_marten.py` writes the Marten's parts itself.
    "wpn_marten": {"part_trigger": [((-0.004, 0.019, -0.089), (0.004, 0.051, -0.074))]},
    "wpn_ump9": {"part_trigger": [((-0.004, 0.019, -0.089), (0.004, 0.051, -0.075))]},
}

# Rear notch on the front of the dust cover and the post inside the front guard.
AK_SIGHTS = join(
    box(-0.156, -0.140, 0.0940, 0.0990, 0.0070, DARK),
    box(-0.156, -0.140, 0.0990, 0.1045, 0.0022, DARK, x=-0.0048),
    box(-0.156, -0.140, 0.0990, 0.1045, 0.0022, DARK, x=0.0048),
    box(-0.440, -0.434, 0.0900, 0.1045, 0.0014, DARK),
)


# The torn strip of the M4's magazine left on the body, and the well that takes its place.
M4_STRIP = ((-0.014, -0.025, -0.215), (0.014, 0.016, -0.147))
M4_WELL = [(-0.2215, -0.030), (-0.1385, -0.026), (-0.1385, 0.020), (-0.2215, 0.020)]


def loose_pieces(corners):
    """For every triangle (n, 3, 3), the number of the connected piece it belongs to."""
    _, index = np.unique(corners.reshape(-1, 3).round(5), axis=0, return_inverse=True)
    piece = np.arange(index.max() + 1)
    index = index.reshape(-1, 3)
    while True:  # every corner takes the lowest number among its triangles until nothing changes
        low = piece[index].min(1)
        new = piece.copy()
        np.minimum.at(new, index.reshape(-1), np.repeat(low, 3))
        if (new == piece).all():
            return low
        piece = new


def add_shape(glb, prim, shape):
    attrs, tris = glb.primitive_arrays(prim)
    base = len(attrs["POSITION"])
    extra = dict(zip(("POSITION", "NORMAL", "TEXCOORD_0"), (s.reshape(-1, s.shape[-1]) for s in shape)))
    attrs = {k: np.concatenate([v, extra[k]]) for k, v in attrs.items()}
    more = np.arange(base, base + len(extra["POSITION"])).reshape(-1, 3)
    glb.set_primitive(prim, attrs, np.concatenate([tris, more]))


def mend_m4(glb, body):
    """Sorts the cut's crumbs back to the gun or the magazine and adds a plain magazine well."""
    prim = glb.doc["meshes"][glb.doc["nodes"][body]["mesh"]]["primitives"][0]
    attrs, tris = glb.primitive_arrays(prim)
    path = OUT / "wpn_m4_mag.glb"
    mag = Glb(path)
    node = next(i for i, n in enumerate(mag.doc["nodes"]) if "mesh" in n)
    mag.doc["meshes"] = [mag.doc["meshes"][mag.doc["nodes"][node]["mesh"]]]
    mag.doc["nodes"][node]["mesh"] = 0
    mag_prim = mag.doc["meshes"][0]["primitives"][0]
    mag_attrs, mag_tris = mag.primitive_arrays(mag_prim)
    # Both files share one vertex list, so a triangle means the same in either.
    if not np.array_equal(mag_attrs["POSITION"], attrs["POSITION"]):
        raise SystemExit("wpn_m4 and wpn_m4_mag no longer share their vertices")
    m = world_matrix(glb.doc, body)
    points = attrs["POSITION"] @ m[:3, :3].T + m[:3, 3]
    piece = loose_pieces(points[tris])
    inside = ((points >= M4_STRIP[0]) & (points <= M4_STRIP[1])).all(1)[tris].all(1)
    strip = np.array([inside[piece == p].all() for p in piece])
    pool = np.concatenate([mag_tris, tris[strip]])
    piece = loose_pieces(points[pool])
    box_mag = piece == np.bincount(piece).argmax()
    mag_prim["indices"] = mag.add(pool[box_mag], "SCALAR", 34963)
    compact(mag)
    mag.save(path)
    tris = np.concatenate([tris[~strip], pool[~box_mag]])
    prim["indices"] = glb.add(tris, "SCALAR", 34963)
    # The well takes the receiver's colour: the texel of the side it grows out of.
    side = np.linalg.norm(points[tris].mean(1) - [0.017, 0.02, -0.18], axis=1).argmin()
    well = prism(M4_WELL, 0.0158, attrs["TEXCOORD_0"][tris[side]].mean(0))
    well[0] = well[0] - m[:3, 3]
    add_shape(glb, prim, well)


# The M4's palette greys (as found) and what they become.
M4_GREYS = {(108, 108, 108): (58, 60, 65), (109, 109, 109): (58, 60, 65), (64, 64, 64): (34, 34, 36), (144, 144, 144): (82, 84, 88)}


def recolour(glb, greys):
    image = glb.doc["images"][0]
    view = glb.doc["bufferViews"][image["bufferView"]]
    start = view.get("byteOffset", 0)
    pixels = np.array(Image.open(io.BytesIO(bytes(glb.bin[start:start + view["byteLength"]]))).convert("RGB"))
    out = pixels.copy()
    for old, new in greys.items():
        out[(pixels == old).all(2)] = new
    png = io.BytesIO()
    Image.fromarray(out).save(png, "PNG")
    while len(glb.bin) % 4:
        glb.bin.append(0)
    glb.doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(png.getvalue())})
    glb.bin.extend(png.getvalue())
    glb.doc["images"][0] = {"mimeType": "image/png", "bufferView": len(glb.doc["bufferViews"]) - 1}


def shade(path, solid):
    """Bakes how open each corner is to the light into vertex colours."""
    glb = Glb(path)
    prims = [(i, glb.doc["meshes"][n["mesh"]]["primitives"][0]) for i, n in enumerate(glb.doc["nodes"]) if "mesh" in n]
    if any("COLOR_0" in p["attributes"] for _, p in prims):
        return "already shaded"
    if path.stem.startswith("wpn_m4"):
        recolour(glb, M4_GREYS)
    done = {}
    for node, prim in prims:
        key = prim["attributes"]["POSITION"]
        if key not in done:
            m = world_matrix(glb.doc, node)
            at = glb.read(key) @ m[:3, :3].T + m[:3, 3]
            out = glb.read(prim["attributes"]["NORMAL"])
            hidden = np.zeros(len(at))
            for step in (0.006, 0.012, 0.024, 0.040):
                hidden += np.clip(1 - np.maximum(solid.distance(at + out * step), 0) / step, 0, 1) / 4
            light = 1.0 - 0.72 * np.clip(hidden * 1.5, 0, 1)
            # Undersides see the ground, not the sky.
            light *= 0.88 + 0.12 * out[:, 1]
            done[key] = glb.add(np.c_[light, light, light, np.ones(len(light))], "VEC4", 34962)
        prim["attributes"]["COLOR_0"] = done[key]
    compact(glb)
    glb.save(path)
    return "shaded"


def split(path, parts):
    glb = Glb(path)
    nodes = glb.doc["nodes"]
    if any(n.get("name", "").startswith("part_") for n in nodes):
        return "already split"
    body = next(i for i, n in enumerate(nodes) if "mesh" in n)
    prim = glb.doc["meshes"][nodes[body]["mesh"]]["primitives"][0]
    if path.stem == "wpn_ak47":
        add_shape(glb, prim, AK_SIGHTS)
    if path.stem == "wpn_m4":
        mend_m4(glb, body)
    attrs, tris = glb.primitive_arrays(prim)
    m = world_matrix(glb.doc, body)
    corners = (attrs["POSITION"] @ m[:3, :3].T + m[:3, 3])[tris]
    piece = loose_pieces(corners)
    ids = np.unique(piece)
    low = np.array([corners[piece == i].min((0, 1)) for i in ids])
    high = np.array([corners[piece == i].max((0, 1)) for i in ids])
    rest = np.ones(len(tris), bool)
    siblings = next((n["children"] for n in nodes if body in n.get("children", [])), glb.doc["scenes"][0]["nodes"])
    told = []
    for name, boxes in parts.items():
        inside = np.zeros(len(ids), bool)
        for a, b in boxes:
            inside |= (low >= a).all(1) & (high <= b).all(1)
        mine = np.isin(piece, ids[inside]) & rest
        if not mine.any():
            raise SystemExit(f"{path.name}: no loose piece in the box of {name}")
        rest &= ~mine
        glb.doc["meshes"].append({"name": name, "primitives": [
            {**prim, "attributes": dict(prim["attributes"]), "indices": glb.add(tris[mine], "SCALAR", 34963)}]})
        nodes.append({"name": name, "mesh": len(glb.doc["meshes"]) - 1})
        siblings.append(len(nodes) - 1)
        told.append(f"{name} {mine.sum()}")
    prim["indices"] = glb.add(tris[rest], "SCALAR", 34963)
    compact(glb)
    glb.save(path)
    return f"body {rest.sum()}, " + ", ".join(told) + " triangles"


if __name__ == "__main__":
    from check_grips import FILES, Solid, gun_triangles

    for stem, parts in PARTS.items():
        print(stem, split(OUT / f"{stem}.glb", parts))
    for kind, name in FILES.items():
        tris = gun_triangles(kind)
        solid = Solid(tris, tris.min((0, 1)) - 0.05, tris.max((0, 1)) + 0.05, step=0.003)
        for path in sorted(OUT.glob(f"wpn_{name}*.glb")):
            print(path.stem, shade(path, solid))
