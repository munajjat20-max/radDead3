"""Pictures and mesh checks of the zombie models, for judging them before and after a change.

    blender --background --factory-startup --python tools/zombie_views.py -- <out> [model ...]
            [--checks] [--overview] [--selftest]

A model is a file name without `zombie_` and `.glb` (`male_a`); none means every one.
Writes `<out>/sheets/<model>.png` (ten angles, face, chest, hands, feet), `<model>_far.png` (the light
body) and `<model>_bent.png` (elbows and knees bent 90 degrees, shoulders 60, 90, 150 and straight up, hips
60 and 90, wrists 21 and ankles 30 both ways, one at a time: two rows for the left side, two for the right),
`<model>_far_bent.png` the same for the light body.
`--checks` only measures, into `<out>/checks.json`; `--overview` only draws every model side by
side, into `<out>/overview.png`. Anything RED is the back of a face: a hole or a flipped face.
"""
import json
import struct
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

MODELS = Path(__file__).resolve().parent.parent / "crates/zs_game/assets/models/zombies"
PEOPLE = ["walker_male_a", "walker_male_b", "walker_female_a", "walker_female_b", "brute_male", "brute_female",
          "sprinter_male", "sprinter_female", "limper_male", "limper_female", "listener_male", "listener_female"]
ALL = PEOPLE + [f"{sex}_{n}" for sex in ("male", "female") for n in "abcde"] + ["crawler", "screamer", "bloater", "riot", "berserker"]
SIZE = 400
GREY = 0.42
CLOTH = "cloth"
# (joint, degrees about the zombie's left-right axis) for the bend test: the way each one folds.
BENDS = {"elbow": ("ForeArm", -90), "shoulder 60": ("Arm", -60), "shoulder": ("Arm", -90), "shoulder 150": ("Arm", -150), "arm up": ("Arm", -180),
         "wrist in": ("Hand", 21), "wrist out": ("Hand", -21), "hip 60": ("UpLeg", -60), "hip": ("UpLeg", -90), "knee": ("Leg", 90),
         "ankle up": ("Foot", -30), "ankle down": ("Foot", 30)}
BERSERKER = {"Arm": "upper_arm", "ForeArm": "forearm", "Hand": "hand", "UpLeg": "thigh", "Leg": "shin", "Foot": "foot",
             "Head": "head", "HandMiddle1": "finger_middle.01"}


# --- loading ----------------------------------------------------------------------------------


def load(name):
    """Empties the scene and imports a model with its far mesh, which the file keeps out of its scene."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    raw = (MODELS / f"zombie_{name}.glb").read_bytes()
    size = struct.unpack("<I", raw[12:16])[0]
    gltf = json.loads(raw[20:20 + size])
    shown = gltf["scenes"][0]["nodes"]
    children = {c for n in gltf["nodes"] for c in n.get("children", [])}
    shown += [i for i, n in enumerate(gltf["nodes"]) if "mesh" in n and i not in shown and i not in children]
    text = json.dumps(gltf).encode()
    text += b" " * (-len(text) % 4)
    rest = raw[20 + size:]
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "model.glb"
        path.write_bytes(struct.pack("<4sII", b"glTF", 2, 20 + len(text) + len(rest)) + struct.pack("<I4s", len(text), b"JSON") + text + rest)
        bpy.ops.import_scene.gltf(filepath=str(path), guess_original_bind_pose=False)
    armature = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    armature.data.pose_position = "REST"
    bpy.context.view_layer.update()
    skinned = [o for o in bpy.data.objects if o.type == "MESH" and any(m.type == "ARMATURE" for m in o.modifiers)]
    for o in [o for o in bpy.data.objects if o.type == "MESH" and o not in skinned]:
        bpy.data.objects.remove(o)  # the importer's bone shapes
    far = next((o for o in skinned if o.name.split(".")[0].endswith("_far")), None)
    near = next(o for o in skinned if o is not far)
    return armature, near, far


def bone_name(armature, side, joint):
    """The bone's name in this rig, or None."""
    name = f"mixamorig:{side}{joint}"
    if name not in armature.data.bones:
        name = BERSERKER[joint] + (f".{side[0]}" if side else "") + "_Armature"
    return name if name in armature.data.bones else None


def bone_at(armature, side, joint):
    name = bone_name(armature, side, joint)
    return name and armature.matrix_world @ armature.data.bones[name].head_local


def carried(armature, side, joint):
    """Every bone that turns with this one."""
    bone = armature.data.bones[bone_name(armature, side, joint)]
    out = {bone.name} | {b.name for b in bone.children_recursive}
    foot = armature.data.bones.get(f"lk_foot.{side[0]}_Armature")
    if foot and joint in ("Leg", "UpLeg"):  # the berserker's feet hang from its root
        out |= {foot.name} | {b.name for b in foot.children_recursive}
    return out


# --- numbers ----------------------------------------------------------------------------------


def arrays(obj):
    """World positions and triangles."""
    mesh = obj.data
    mesh.calc_loop_triangles()
    co = np.empty(len(mesh.vertices) * 3)
    mesh.vertices.foreach_get("co", co)
    tris = np.empty(len(mesh.loop_triangles) * 3, int)
    mesh.loop_triangles.foreach_get("vertices", tris)
    m = np.array(obj.matrix_world)
    return co.reshape(-1, 3) @ m[:3, :3].T + m[:3, 3], tris.reshape(-1, 3)


def welded(co, tris):
    """Triangles over places instead of vertices: a texture seam is not an open edge."""
    _, first, place = np.unique(np.round(co, 5), axis=0, return_index=True, return_inverse=True)
    tris = place.reshape(-1)[tris]
    whole = (tris[:, 0] != tris[:, 1]) & (tris[:, 1] != tris[:, 2]) & (tris[:, 0] != tris[:, 2])
    return co[first], tris[whole], int((~whole).sum())


def pieces(count, tris):
    """Which connected piece each triangle belongs to."""
    root = list(range(count))

    def find(a):
        while root[a] != a:
            root[a] = root[root[a]]
            a = root[a]
        return a

    for a, b, c in tris.tolist():
        root[find(a)] = root[find(b)] = find(c)
    return np.unique([find(a) for a in tris[:, 0].tolist()], return_inverse=True)[1]


def topology(co, tris):
    co, tris, slivers = welded(co, tris)
    edges = defaultdict(list)
    for t in tris.tolist():
        for a, b in zip(t, t[1:] + t[:1]):
            edges[min(a, b), max(a, b)].append(a < b)
    piece = pieces(len(co), tris)
    corners = co[tris]
    volume = np.einsum("ij,ij->i", corners[:, 0], np.cross(corners[:, 1], corners[:, 2])) / 6
    open_pieces = {int(piece[i]) for i, t in enumerate(tris.tolist()) for a, b in zip(t, t[1:] + t[:1]) if len(edges[min(a, b), max(a, b)]) == 1}
    count = piece.max() + 1
    # Under a cubic millimetre is a sliver, folded flat rather than turned.
    inside_out = [p for p in range(count) if p not in open_pieces and volume[piece == p].sum() < -1e-9]
    # Pieces that reach the biggest one, through each other if need be.
    trees = [BVHTree.FromPolygons(co.tolist(), tris[piece == p].tolist()) for p in range(count)]
    points = [co[np.unique(tris[piece == p])] for p in range(count)]
    body = int(np.bincount(piece).argmax())
    reached, front = {body}, [body]
    while front:
        a = front.pop()
        for b in set(range(count)) - reached:
            if trees[a].overlap(trees[b]) or any(trees[a].find_nearest(Vector(p), 0.005)[0] for p in points[b]):
                reached.add(b)
                front.append(b)
    floating = [p for p in range(count) if p not in reached]
    return {
        "open_edges": sum(len(e) == 1 for e in edges.values()),
        "non_manifold_edges": sum(len(e) > 2 for e in edges.values()),
        "flipped_edges": sum(len(e) == 2 and e[0] == e[1] for e in edges.values()),
        "inside_out_pieces": len(inside_out), "pieces": int(count), "slivers": slivers,
        "floating": [{"triangles": int((piece == p).sum()), "at": np.round(points[p].mean(0), 2).tolist()} for p in floating],
    }


def bent(armature, obj, co, side, joint, degrees):
    """The world positions with one joint turned, by the same sums the game skins with."""
    pivot = np.array(bone_at(armature, side, joint))
    turn = np.array(Matrix.Rotation(np.radians(degrees), 3, "X"))
    moving = {obj.vertex_groups[n].index for n in carried(armature, side, joint) if n in obj.vertex_groups}
    share = np.array([[sum(g.weight for g in v.groups if g.group in moving)] for v in obj.data.vertices])
    return co + share * ((co - pivot) @ turn.T + pivot - co)


def has_legs(name):
    return name != "crawler"


def stretch(armature, obj, name):
    co, tris = arrays(obj)
    edges = np.unique(np.sort(np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]]), 1), axis=0)
    length = lambda p: np.linalg.norm(p[edges[:, 0]] - p[edges[:, 1]], axis=1)
    rest = length(co)
    out = {}
    for word, (joint, degrees) in BENDS.items():
        if joint in ("Leg", "UpLeg", "Foot") and not has_legs(name):
            continue
        for side in ("Left", "Right"):
            now = length(bent(armature, obj, co, side, joint, degrees))
            # An edge under 3 mm may double and still not be seen.
            bad = (now > 2 * rest) & (now > 0.006)
            out[f"{word}_{side[0]}"] = {"edges": int(bad.sum()), "worst": round(float((now / np.maximum(rest, 0.003)).max()), 1),
                                        "longest_cm": round(float(now[bad].max() * 100), 1) if bad.any() else 0}
    return out


def measure(armature, obj, name):
    co, tris = arrays(obj)
    groups = [[g.weight for g in v.groups if g.weight > 0] for v in obj.data.vertices]
    shoulder = [bone_at(armature, side, "Arm") for side in ("Left", "Right")]
    level = co[np.abs(co[:, 2] - shoulder[0].z) < 0.04]
    return topology(co, tris) | {
        "triangles": len(tris), "vertices": len(co),
        "height": round(float(np.ptp(co[:, 2])), 3), "lowest": round(float(co[:, 2].min()), 3),
        "shoulder_width": round(float(np.ptp(level[:, 0])), 3), "shoulder_joints": round((shoulder[0] - shoulder[1]).length, 3),
        "no_weight": sum(not g for g in groups), "over_4_weights": sum(len(g) > 4 for g in groups),
        "weights_not_1": sum(abs(sum(g) - 1) > 0.02 for g in groups if g),
        "textures": sorted({f"{i.size[0]}x{i.size[1]}" for i in bpy.data.images if i.size[0]}), "images": sum(i.size[0] > 0 for i in bpy.data.images),
        "stretch": stretch(armature, obj, name),
    }


def self_test():
    """A closed box is clean; one with a face gone, a face turned and a far-off piece is not."""
    v = np.array([(x, y, z) for x in (0, 1) for y in (0, 1) for z in (0, 1)], float)
    f = np.array([(0, 1, 3), (0, 3, 2), (4, 6, 7), (4, 7, 5), (0, 4, 5), (0, 5, 1), (2, 3, 7), (2, 7, 6), (0, 2, 6), (0, 6, 4), (1, 5, 7), (1, 7, 3)])
    good = topology(v, f)
    assert not (good["open_edges"] or good["flipped_edges"] or good["inside_out_pieces"] or good["floating"]), good
    assert topology(v, f[:, ::-1])["inside_out_pieces"] == 1
    bad = f.copy()
    bad[0] = bad[0][::-1]
    bad = topology(np.concatenate([v, v + 5]), np.concatenate([bad, f[1:] + 8]))
    assert bad["open_edges"] == 3 and bad["flipped_edges"] == 3 and len(bad["floating"]) == 1, bad
    print("self-test passed")


# --- pictures ---------------------------------------------------------------------------------


def studio(*bodies):
    for obj in filter(None, bodies):
        cull_cloth(obj)
    scene = bpy.context.scene
    engines = scene.render.bl_rna.properties["engine"].enum_items.keys()
    scene.render.engine = "BLENDER_EEVEE" if "BLENDER_EEVEE" in engines else "BLENDER_EEVEE_NEXT"
    scene.eevee.taa_render_samples = 8
    scene.render.resolution_x = scene.render.resolution_y = SIZE
    scene.render.film_transparent = True
    scene.view_settings.view_transform = "Standard"
    scene.render.image_settings.file_format = "PNG"
    scene.world = bpy.data.worlds.new("grey")
    scene.world.use_nodes = True
    scene.world.node_tree.nodes["Background"].inputs[0].default_value = (1, 1, 1, 1)
    scene.world.node_tree.nodes["Background"].inputs[1].default_value = 0.9
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.type = "ORTHO"
    camera.data.clip_start = 0.01
    scene.collection.objects.link(camera)
    scene.camera = camera
    # The lamp hangs on the camera, up and to the left, so every angle is lit alike.
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy = 3.2
    sun.data.use_shadow = False
    sun.parent = camera
    sun.rotation_euler = (np.radians(-35), np.radians(-35), 0)
    scene.collection.objects.link(sun)
    for material in [m for m in bpy.data.materials if not m.name.startswith(CLOTH)]:
        paint_backs_red(material)
    return camera


def paint_backs_red(material):
    if not material.use_nodes:
        return
    nodes, links = material.node_tree.nodes, material.node_tree.links
    out = next((n for n in nodes if n.type == "OUTPUT_MATERIAL"), None)
    if not out or not out.inputs[0].links:
        return
    front = out.inputs[0].links[0].from_socket
    red, mix, side = nodes.new("ShaderNodeEmission"), nodes.new("ShaderNodeMixShader"), nodes.new("ShaderNodeNewGeometry")
    red.inputs[0].default_value = (1, 0, 0, 1)
    links.new(side.outputs["Backfacing"], mix.inputs[0])
    links.new(front, mix.inputs[1])
    links.new(red.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], out.inputs[0])
    material.use_backface_culling = False


def picture(camera, middle, way, wide):
    """One square view of `middle` from the side `way`, `wide` metres across, as rows of RGBA from the bottom."""
    way = Vector(way).normalized()
    camera.data.ortho_scale = wide
    camera.location = Vector(middle) + way * 5
    up = "Y" if abs(way.z) < 0.99 else "X"
    camera.rotation_euler = way.to_track_quat("Z", up).to_euler()
    if up == "X":  # from right above or below: the zombie's front at the foot of the picture
        camera.rotation_euler = (0, 0, 0) if way.z > 0 else (np.pi, 0, 0)
    with tempfile.TemporaryDirectory() as folder:
        bpy.context.scene.render.filepath = str(Path(folder) / "view.png")
        bpy.ops.render.render(write_still=True)
        image = bpy.data.images.load(bpy.context.scene.render.filepath)
        pixels = np.empty(SIZE * SIZE * 4, np.float32)
        image.pixels.foreach_get(pixels)
        bpy.data.images.remove(image)
    return pixels.reshape(SIZE, SIZE, 4)


def over_grey(view):
    return view[..., :3] * view[..., 3:] + GREY * (1 - view[..., 3:])


def save(rows, path):
    """Rows of pictures, top row first, with a thin line between them."""
    lined = [np.concatenate([np.pad(p, ((1, 1), (1, 1), (0, 0))) for p in row], 1) for row in rows]
    wide = max(r.shape[1] for r in lined)
    sheet = np.concatenate([np.pad(r, ((0, 0), (0, wide - r.shape[1]), (0, 0)), constant_values=GREY) for r in lined[::-1]], 0)
    image = bpy.data.images.new("sheet", sheet.shape[1], sheet.shape[0])
    image.pixels.foreach_set(np.dstack([sheet, np.ones(sheet.shape[:2])]).astype(np.float32).ravel())
    path.parent.mkdir(parents=True, exist_ok=True)
    image.filepath_raw, image.file_format = str(path), "PNG"
    image.save()
    print("wrote", path)


def only(shown, *others):
    shown.hide_render = False
    for o in others:
        if o:
            o.hide_render = True


def around(co):
    low, high = co.min(0), co.max(0)
    return (low + high) / 2, float((high - low).max()) * 1.06


ANGLES = [("front", (0, -1, 0)), ("front left", (1, -1, 0)), ("left", (1, 0, 0)), ("back left", (1, 1, 0)), ("back", (0, 1, 0)),
          ("back right", (-1, 1, 0)), ("right", (-1, 0, 0)), ("front right", (-1, -1, 0)), ("top", (0, 0, 1)), ("bottom", (0, 0, -1))]


def cull_cloth(obj):
    """Cloth is two faces on one spot, one each way. Draws each from its own side only, as the game
    does; painted red behind, the two would fight."""
    co, tris = arrays(obj)
    places = np.unique(np.round(co, 5), axis=0, return_inverse=True)[1].reshape(-1)[tris]
    twins, count = np.unique(np.sort(places, 1), axis=0, return_inverse=True, return_counts=True)[1:]
    cloth = np.flatnonzero(count[twins.reshape(-1)] > 1).tolist()
    if cloth:
        material = obj.data.materials[obj.data.polygons[cloth[0]].material_index].copy()
        material.name, material.use_backface_culling = CLOTH, True
        obj.data.materials.append(material)
        for i in cloth:  # the importer makes only triangles
            obj.data.polygons[i].material_index = len(obj.data.materials) - 1


def sheets(name, out):
    armature, near, far = load(name)
    camera = studio(near, far)
    co, _ = arrays(near)
    middle, wide = around(co)
    only(near, far)
    views = [over_grey(picture(camera, middle, way, wide if way[2] == 0 else 1.1)) for _, way in ANGLES]
    head = bone_at(armature, "", "Head") + Vector((0, 0, 0.06))
    views.append(over_grey(picture(camera, head, (0.25, -1, 0.05), 0.38)))
    views.append(over_grey(picture(camera, (0, 0, 1.25), (0.25, -1, 0.05), 0.75)))
    for joint, wide_part, way in (("HandMiddle1", 0.26, (0.8, -0.8, 0.1)), ("Foot", 0.36, (0.6, -1, 0.5))):
        for side, s in (("Left", 1), ("Right", -1)):
            views.append(over_grey(picture(camera, bone_at(armature, side, joint), (s * way[0], way[1], way[2]), wide_part)))
    save([views[:5], views[5:10], views[10:]], out / f"sheets/{name}.png")
    if far:
        only(far, near)
        save([[over_grey(picture(camera, middle, way, wide)) for way in ((0, -1, 0), (1, 0, 0), (0, 1, 0))]], out / f"sheets/{name}_far.png")
        only(near, far)
    for body, word in ((near, ""), (far, "_far")):
        if body:
            only(body, near if body is far else far)
            save(bends(armature, body, name, camera), out / f"sheets/{name}{word}_bent.png")


def bends(armature, body, name, camera):
    """The bent joints, from the sides that show the fold."""
    co, _ = arrays(body)
    inverse = np.array(body.matrix_world.inverted())
    for m in body.modifiers:
        if m.type == "ARMATURE":
            m.show_render = False
    rows = []
    for side, s in (("Left", 1), ("Right", -1)):
        rows += [[], []]
        for joint, degrees in BENDS.values():
            if joint in ("Leg", "UpLeg", "Foot") and not has_legs(name):
                continue
            moved = bent(armature, body, co, side, joint, degrees)
            body.data.vertices.foreach_set("co", (moved @ inverse[:3, :3].T + inverse[:3, 3]).ravel())
            body.data.update()
            at = bone_at(armature, side, joint)
            wide = 0.36 if joint in ("Hand", "Foot") else 0.6
            rows[-2].append(over_grey(picture(camera, at, (s, -0.5, 0.15), wide)))
            rows[-1].append(over_grey(picture(camera, at, (s, 0.7, 0.15), wide)))
    return rows


def overview(names, out):
    """Every model from the front, in black from the front, and in black from the side, at one scale."""
    rows, shapes = [[], [], []], []
    for name in names:
        _, near, far = load(name)
        camera = studio(near, far)
        only(near, far)
        cut = slice(SIZE // 5, SIZE - SIZE // 5)
        front, side = (picture(camera, (0, 0, 0.98), way, 2.05) for way in ((0, -1, 0), (1, 0, 0)))
        rows[0].append(over_grey(front)[:, cut])
        for row, view in zip(rows[1:], (front, side)):
            row.append(np.repeat(0.8 * (1 - view[:, cut, 3:]), 3, 2))
        shapes.append((front[..., 3] > 0.5, side[..., 3] > 0.5))
    save(rows, out / "overview.png")
    alike = [(round(float(np.mean([(a & b).sum() / (a | b).sum() for a, b in zip(shapes[i], shapes[j])])), 3), names[i], names[j])
             for i in range(len(names)) for j in range(i)]
    (out / "silhouettes.json").write_text(json.dumps(sorted(alike, reverse=True)))


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    flags = {a for a in args if a.startswith("--")}
    if "--selftest" in flags:
        return self_test()
    out, *names = [a for a in args if a not in flags]
    out, names = Path(out).resolve(), names or ALL
    out.mkdir(parents=True, exist_ok=True)
    if "--checks" in flags:
        found = {}
        for name in names:
            armature, near, far = load(name)
            found[name] = {"near": measure(armature, near, name)} | ({"far": measure(armature, far, name)} if far else {})
        (out / "checks.json").write_text(json.dumps(found, indent=1))
    elif "--overview" in flags:
        overview(names, out)
    else:
        for name in names:
            sheets(name, out)


main()
