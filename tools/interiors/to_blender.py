"""Adds the furnished buildings and the prison compound to a Blender file, one collection each.

    blender -b "Map build/raddead_map.blend" --factory-startup -P tools/interiors/to_blender.py -- [save as.blend]

Reads the finished kit and `map_instances.csv`, so it always shows what the game shows. Only ever adds
(or renews) the collection "Interiors"; nothing else in the file is touched. Without a name it first
copies the file to `<name>_backup_<date>.blend`, then saves in place.
"""
import csv
import datetime
import math
import re
import shutil
import sys
from pathlib import Path

import bpy
from mathutils import Matrix

ASSETS = Path(__file__).resolve().parents[2] / "crates" / "zs_game" / "assets"
KIT = ASSETS / "models" / "map" / "map_kit.glb"
TOP = "Interiors"
PRISON = "Lm_prison"    # the cell house's shell; the compound is the ground round it
GAP = 40.0              # metres between the sample buildings, laid out beside the prison


def rows():
    with open(ASSETS / "terrain" / "map_instances.csv", newline="") as f:
        for r in list(csv.reader(f))[1:]:
            yield r[0], r[1], *(float(c) for c in r[2:9])


def place(x, y, z, yaw, sx, sy, sz):
    """The game's y-up placement as a z-up matrix."""
    return Matrix.Translation((x, -z, y)) @ Matrix.Rotation(yaw, 4, "Z") @ Matrix.Diagonal((sx, sz, sy, 1.0))


def main(save_as):
    here = Path(bpy.data.filepath)
    if not save_as:
        backup = here.with_name(f"{here.stem}_backup_{datetime.date.today():%Y-%m-%d}.blend")
        if not backup.exists():
            shutil.copy2(here, backup)
        print("backup", backup)

    old = bpy.data.collections.get(TOP)
    if old:
        for o in list(old.all_objects):
            bpy.data.objects.remove(o)
        for c in list(old.children_recursive) + [old]:
            bpy.data.collections.remove(c)
    top = bpy.data.collections.new(TOP)
    bpy.context.scene.collection.children.link(top)

    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(KIT))
    kit = [o for o in bpy.data.objects if o not in before]
    placed = list(rows())
    wanted = {r[1] for r in placed}    # some real names end in .001 too
    models = {o.name if o.name in wanted else re.sub(r"\.\d{3}$", "", o.name): (o.data, o.matrix_world.copy())
              for o in kit if o.type == "MESH"}

    def add(where, node, matrix):
        if node in models:
            data, own = models[node]
            o = bpy.data.objects.new(node, data)
            o.matrix_world = matrix @ own
            where.objects.link(o)

    def collection(name, parent=top):
        c = bpy.data.collections.new(name)
        parent.children.link(c)
        return c

    spots = {}
    for r in placed:
        spots.setdefault((round(r[2], 1), round(r[4], 1)), []).append(r)
    jail = next(r for r in placed if r[1].split("~")[0] == PRISON)
    yard = next(r for r in placed if r[1].startswith("Pr_"))
    print("cell house at", jail[2], jail[4], "first yard piece at", yard[2], yard[4])

    house, compound = collection("Prison"), collection("Prison compound")
    seen, n = set(), 0
    for r in placed:
        if r[1].startswith("Int_") and r[1] not in seen:
            group = spots[round(r[2], 1), round(r[4], 1)]
            names = {g[1] for g in group if g[1].startswith("Int_")}
            seen |= names
            if group[0][2:5] == jail[2:5] or any(g[1] == jail[1] for g in group):
                for g in group:
                    add(house, g[1], place(*g[2:]))
                continue
            shell = next((g[1].split("~")[0] for g in group if not g[1].startswith("Int_")), r[1])
            look = "".join(sorted({m.group(1) for g in names if (m := re.search(r"_([a-z])$", g))}))
            c = collection(f"{shell} {look}".strip())
            at = Matrix.Translation((jail[2] - 300 + GAP * (n % 16), -jail[4] - 250 - GAP * (n // 16), 0))
            n += 1
            base = place(*r[2:]).inverted()
            for g in group:
                add(c, g[1], at @ base @ place(*g[2:]))
    cx, cz = jail[2], jail[4] + 48.0
    for r in placed:
        if abs(r[2] - cx) < 110 and abs(r[4] - cz) < 95 and r[2:5] != jail[2:5]:
            add(compound, r[1], place(*r[2:]))

    for o in kit:
        bpy.data.objects.remove(o)
    for c in top.children_recursive:
        print("COL", c.name, len(c.objects))
        assert c.objects, f"{c.name} is empty"
    assert house.objects and compound.objects and n, "something is missing"
    bpy.ops.wm.save_as_mainfile(filepath=str(save_as or here), compress=True)


main(sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv[:-1] else None)
