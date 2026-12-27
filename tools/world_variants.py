#!/usr/bin/env python3
"""The last word on the buildings' looks: three paint schemes for every cloned house, handed out town
by town, and far fewer materials in the kit.

    python tools/world_variants.py

Run after world_scenes.py and before map_windows.py.

* Each house and block kind gets looks "~b" and "~c": the same mesh data with other vertex colours
  (the blocks' looks are whole models, `add_blocks.apartments`). City A is grey and rendered, City B
  brick and warm, the port cold and rusty, the villages mixed.
* Materials that were one texture in different tints become one material; the tint moves into the
  vertices. Parts of a mesh that share a material become one part, so one draw.
* The old houses' two plaster textures become one, twice the size, with the bare brick in fewer places.
"""
import io

import numpy as np
from PIL import Image

import concept
from add_blocks import save_instances
from fix_buildings import INSTANCES, KIT, read_csv
from glb_edit import Glb, compact
from rework_map import PLACES
from world_kit import tint
from world_textures import ensure_material, render_texture

HOUSES = ("R2_", "R3_", "building ", "house_Material")
# look: {part of a wall or roof material's name: tint over it}
LOOKS = {
    "~b": {"RD_plaster_cream": tint(142, 152, 154), "RD_plaster_green": tint(158, 154, 142), "RD_brick": (0.66, 0.67, 0.72), "RD_wood": (1.5, 1.6, 1.6),
           "RD_roof_rust": (0.62, 0.68, 0.74), "RD_roof_shingle": (0.9, 0.95, 1.05), "RD_trim": (1.5, 1.5, 1.45)},
    "~c": {"RD_plaster_cream": tint(160, 128, 104), "RD_plaster_green": tint(122, 132, 146), "RD_brick": (1.1, 0.96, 0.8), "RD_wood": (1.05, 0.72, 0.58),
           "RD_roof_rust": (0.85, 0.7, 0.62), "RD_roof_shingle": (1.25, 0.85, 0.7), "RD_trim": (0.75, 0.8, 0.8)},
    "": {"RD_plaster_cream": tint(172, 164, 142), "RD_plaster_green": tint(116, 132, 116)},
}
# town: chances of the looks "", "~b", "~c", for houses and for blocks
HOUSE_MIX = {"City A": (0.35, 0.55, 0.1), "City B": (0.4, 0.0, 0.6), "Port": (0.3, 0.7, 0.0)}
BLOCK_MIX = {"City A": (0.2, 0.45, 0.35), "City B": (0.75, 0.0, 0.25)}
VILLAGE_MIX = (0.5, 0.15, 0.35)


def image_mean(kit, material):
    """The mean linear brightness of a material's texture."""
    texture = kit.doc["textures"][material["pbrMetallicRoughness"]["baseColorTexture"]["index"]]
    view = kit.doc["bufferViews"][kit.doc["images"][texture["source"]]["bufferView"]]
    start = view.get("byteOffset", 0)
    pixels = np.asarray(Image.open(io.BytesIO(bytes(kit.bin[start:start + view["byteLength"]]))).convert("RGB"), float) / 255
    return (pixels ** 2.2).reshape(-1, 3).mean(0)


def colours(attrs):
    return attrs["COLOR_0"] if "COLOR_0" in attrs else np.ones((len(attrs["POSITION"]), 4))


def repaint(kit):
    """Looks "~b" and "~c" of every house, and the soot at the foot of all their walls."""
    doc, mats = kit.doc, [m["name"] for m in kit.doc["materials"]]
    for node in [n for n in doc["nodes"] if n.get("name", "").startswith(HOUSES)]:
        prims = doc["meshes"][node["mesh"]]["primitives"]
        parts = [(p, kit.primitive_arrays(p)[0], mats[p["material"]]) for p in prims]
        for look in ("~b", "~c", ""):
            made = []
            for prim, attrs, mat in parts:
                new = {**prim, "attributes": dict(prim["attributes"])}
                if mat != "Glass":
                    c = colours(attrs)
                    c[:, :3] *= LOOKS[look].get(mat, (1, 1, 1))
                    floor = attrs["POSITION"][:, 1] - (0.0 if node["name"][:2] in ("R2", "R3", "bu") else -4.8)
                    grad = (0.55 + 0.45 * np.clip(floor / 1.4, 0, 1)) * (1.0 - 0.08 * np.clip((floor - 2.4) / 1.5, 0, 1))
                    c[:, :3] *= grad[:, None]
                    new["attributes"]["COLOR_0"] = kit.add(c, "VEC4", 34962)
                made.append(new)
            if look:
                doc["meshes"].append({"name": node["name"] + look, "primitives": made})
                doc["nodes"].append({"name": node["name"] + look, "mesh": len(doc["meshes"]) - 1})
                doc["scenes"][doc.get("scene", 0)]["nodes"].append(len(doc["nodes"]) - 1)
            else:
                doc["meshes"][node["mesh"]] = {**doc["meshes"][node["mesh"]], "primitives": made}


def fold(kit):
    """One material per texture: tints go into the vertices, and equal materials of a mesh are joined."""
    doc = kit.doc
    mats = doc["materials"]
    for name in ("RD_render", "RD_sheet", "RD_signs", "RD_decor"):
        ensure_material(kit, name)
    index = {m["name"]: i for i, m in enumerate(mats)}
    source = lambda m: doc["textures"][m["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]
    owner = {}    # texture: the plain material that shows it
    for i, m in enumerate(mats):
        if "baseColorTexture" in m["pbrMetallicRoughness"] and m["pbrMetallicRoughness"].get("baseColorFactor", [1] * 4)[:3] == [1, 1, 1]:
            owner.setdefault(source(m), i)
    cream, green, rust = (source(mats[index[n]]) for n in ("RD_plaster_cream", "RD_plaster_green", "RD_roof_rust"))
    mean = {n: image_mean(kit, mats[index[n]]) for n in ("RD_plaster_cream", "RD_plaster_green", "RD_roof_rust", "RD_render", "RD_sheet")}
    move = {}    # material: (new material, tint, texture scale)
    for i, m in enumerate(mats):
        p = m["pbrMetallicRoughness"]
        if "baseColorTexture" not in p or m.get("alphaMode") == "MASK":
            continue
        factor, s = np.array(p.get("baseColorFactor", [1] * 4)[:3], float), source(m)
        if owner[s] == i:
            if s == green:    # the houses' green render: tinted already, on the shared plaster
                move[i] = (index["RD_plaster_cream"], np.ones(3), 0.5)
            elif s == cream:
                move[i] = (i, np.ones(3), 0.5)
        elif s in (cream, green):    # painted things that borrowed the plaster
            move[i] = (index["RD_render"], factor * mean["RD_plaster_cream" if s == cream else "RD_plaster_green"] / mean["RD_render"], 0.5)
        elif s == rust:
            move[i] = (index["RD_sheet"], factor * mean["RD_roof_rust"] / mean["RD_sheet"], 1.0)
        else:
            move[i] = (owner[s], factor, 1.0)
    for mesh in doc["meshes"]:
        joined = {}
        for prim in mesh["primitives"]:
            attrs, tris = kit.primitive_arrays(prim)
            i = prim["material"]
            to, factor, scale = move.get(i, (i, np.ones(3), 1.0))
            two_sided = mats[i].get("doubleSided", False) and not mats[to].get("doubleSided", False)
            if i in move:
                attrs["COLOR_0"] = colours(attrs)
                attrs["COLOR_0"][:, :3] *= factor
                attrs["TEXCOORD_0"] = attrs["TEXCOORD_0"] * scale
            if two_sided and len(attrs["POSITION"]) == 3 * len(tris):    # loose triangles
                p, n = attrs["POSITION"][tris], attrs["NORMAL"][tris[:, 0]]
                if mats[i]["name"].startswith("RD_rock"):    # a closed stone: only turned to face outward
                    inward = (n * (p.mean(1) - attrs["POSITION"].mean(0))).sum(1) < 0
                    tris[inward] = tris[inward][:, ::-1]
                    attrs["NORMAL"][tris[inward].ravel()] *= -1
                else:
                    base = len(attrs["POSITION"])
                    attrs = {k: np.concatenate([v, -v if k == "NORMAL" else v]) for k, v in attrs.items()}
                    tris = np.concatenate([tris, tris[:, ::-1] + base])
            joined.setdefault(to, []).append((attrs, tris))
        prims = []
        for to, pieces in joined.items():
            keys = set().union(*(a for a, _ in pieces))
            if "COLOR_0" in keys:
                for a, _ in pieces:
                    a["COLOR_0"] = colours(a)
            if keys - {"POSITION", "NORMAL", "TEXCOORD_0", "COLOR_0"} or any(set(a) != keys for a, _ in pieces):
                raise SystemExit(f"{mesh['name']}: parts with different attributes {[set(a) for a, _ in pieces]}")
            start = np.cumsum([0] + [len(a["POSITION"]) for a, _ in pieces])
            attrs = {k: np.concatenate([a[k] for a, _ in pieces]) for k in sorted(keys)}
            tris = np.concatenate([t + s for (_, t), s in zip(pieces, start)])
            # corners that are the same in everything become one
            _, first, same = np.unique(np.round(np.hstack(list(attrs.values())), 4), axis=0, return_index=True, return_inverse=True)
            prim = {"attributes": {}, "material": to}
            kit.set_primitive(prim, {k: v[first] for k, v in attrs.items()}, same.ravel()[tris])
            prims.append(prim)
        mesh["primitives"] = prims
    # the shared plaster of the old houses, and out with what nothing shows any more
    data = io.BytesIO()
    render_texture(512, True).save(data, "PNG")
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(kit.bin), "byteLength": len(data.getvalue())})
    kit.bin.extend(data.getvalue())
    doc["images"][cream] = {"name": "RD_plaster_cream", "mimeType": "image/png", "bufferView": len(doc["bufferViews"]) - 1}
    drop_unused(doc)


def drop_unused(doc):
    used = sorted({p["material"] for m in doc["meshes"] for p in m["primitives"]})
    for mesh in doc["meshes"]:
        for p in mesh["primitives"]:
            p["material"] = used.index(p["material"])
    doc["materials"] = [doc["materials"][i] for i in used]
    slots = [m["pbrMetallicRoughness"]["baseColorTexture"] for m in doc["materials"] if "baseColorTexture" in m["pbrMetallicRoughness"]]
    textures = sorted({s["index"] for s in slots})
    for s in slots:
        s["index"] = textures.index(s["index"])
    doc["textures"] = [doc["textures"][i] for i in textures]
    images = sorted({t["source"] for t in doc["textures"]})
    for t in doc["textures"]:
        t["source"] = images.index(t["source"])
    doc["images"] = [doc["images"][i] for i in images]


def main():
    kit = Glb(KIT)
    rows = read_csv(INSTANCES)
    if any("~" in r[1] for r in rows[1:]):
        raise SystemExit("already painted; run the chain from rework_map.py first")
    before = len(kit.doc["materials"]), sum(len(m["primitives"]) for m in kit.doc["meshes"])
    repaint(kit)
    fold(kit)
    compact(kit)
    kit.save(KIT)

    rng = np.random.default_rng(4)
    towns = list(PLACES)
    at = np.array([concept.world(PLACES[t][0]) for t in towns])
    count = {}
    for r in rows[1:]:
        block = r[1] in ("Block3_A", "Block5_A")
        if r[0] == "B" and (block or r[1].startswith(HOUSES)):
            far = np.hypot(*(at - (float(r[2]), float(r[4]))).T)
            town = towns[int(far.argmin())] if far.min() < 420 else ""
            look = str(rng.choice(["", "~b", "~c"], p=(BLOCK_MIX if block else HOUSE_MIX).get(town, VILLAGE_MIX)))
            r[1] += look
            count[look] = count.get(look, 0) + 1
    save_instances(rows)
    names = {n["name"] for n in kit.doc["nodes"] if "mesh" in n}
    lost = {r[1] for r in rows[1:]} - names
    assert not lost, f"no mesh for {lost}"
    print(f"looks {count}; materials {before[0]} -> {len(kit.doc['materials'])}, mesh parts {before[1]} -> {sum(len(m['primitives']) for m in kit.doc['meshes'])}")


if __name__ == "__main__":
    main()
