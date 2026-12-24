#!/usr/bin/env python3
"""Builds the player's full-body soldier rig from the BAMEN soldier.

    python tools/build_soldier_rig.py

Needs numpy and scipy. Reads, all under crates/zs_game/assets/models/:

* `soldier/soldier.glb`, the rigged soldier (Mixamo skeleton, 79 joints, 11 skinned meshes);
* `soldier_arm_*.glb`, the five first-person arm poses that were fitted against every gun
  in Blender (hand space: palm centre at the origin, fingers toward -z, arm toward +z);
* `fp_soldier_crouch.glb` and `fp_soldier_prone.glb`, the two stance poses made in Blender.

All of those were cut from the same soldier mesh, so every one of their vertices has the
same texture coordinates as one vertex of the rigged soldier. That gives an exact match
between the two, and a least-squares fit of the skeleton's linear-blend skinning recovers
the bone rotations each pose was made with. No bone name or offset is guessed: every name is
checked against the file and every number below comes out of the meshes.

Writes:

* `crates/zs_core/src/soldier_data.rs`: bone names, parents and bind pose, the hand frames
  and finger rotations for each grip, the crouch and prone poses, the eye, the magazine
  pouch and the numbers that turn body space into the glTF nodes' own space.
* `crates/zs_game/assets/models/soldier/soldier_player.glb`: the soldier with every
  triangle that belongs to the head or neck moved into its own `fp_head_*` node, so the game
  can keep the head out of the first-person camera while it still casts a shadow.

Body space is the player's own frame: metres, feet at y = 0, x to the right and -z forward.
The soldier faces +z in its file, so it is turned half a turn and scaled by `SCALE`.
"""

import json
import struct
from pathlib import Path

import numpy as np
from scipy.optimize import least_squares
from scipy.spatial import cKDTree
from scipy.spatial.transform import Rotation

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "crates" / "zs_game" / "assets" / "models"
SOURCE = MODELS / "soldier" / "soldier.glb"
OUT_GLB = MODELS / "soldier" / "soldier_player.glb"
OUT_RS = ROOT / "crates" / "zs_core" / "src" / "soldier_data.rs"

# The arms were baked at this size: a free scale fit of every arm bone gives 0.8551 (see
# `check_scale`). With it the visor, and so the eyes, sit 1.645 m up: the camera's 1.65 m.
SCALE = 0.8551
# Where the eyes are, in the soldier file's own frame (scaled metres, facing +z): behind the
# middle of the visor (the `glass` mesh spans y 1.58 to 1.71 and reaches z 0.114).
EYE_MODEL = (0.0, 1.645, 0.07)
# Where the left palm takes a fresh magazine from the chest rig, in the file's frame: just in
# front of the armour on the left of the chest (its front face is at z 0.15 at that height).
POUCH_MODEL = (0.11, 1.17, 0.21)

P = "mixamorig:"
# The bones the game drives, parents first. Each name is the exact glTF node name.
SPINE = [P + "Hips_01", P + "Spine_02", P + "Spine1_03", P + "Spine2_04", P + "Neck_05", P + "Head_06"]
ARM = {
    "L": [P + "LeftShoulder_08", P + "LeftArm_09", P + "LeftForeArm_010", P + "LeftHand_011"],
    "R": [P + "RightShoulder_032", P + "RightArm_033", P + "RightForeArm_034", P + "RightHand_035"],
}
FINGERS = {
    "L": [P + f"LeftHand{f}{k}_{n:03d}" for f, n0 in
          (("Thumb", 12), ("Index", 16), ("Middle", 20), ("Ring", 24), ("Pinky", 28))
          for k, n in zip((1, 2, 3), range(n0, n0 + 3))],
    "R": [P + f"RightHand{f}{k}_{n:03d}" for f, n0 in
          (("Thumb", 36), ("Index", 40), ("Middle", 44), ("Ring", 47), ("Pinky", 51))
          for k, n in zip((1, 2, 3), range(n0, n0 + 3))],
}
# One bone does not follow the pattern in the file: the right middle finger's third joint.
FINGERS["R"][8] = P + "RightHandMiddle3_00"
LEG = {
    "L": [P + "LeftUpLeg_055", P + "LeftLeg_056", P + "LeftFoot_057", P + "LeftToeBase_058"],
    "R": [P + "RightUpLeg_060", P + "RightLeg_061", P + "RightFoot_062", P + "RightToeBase_063"],
}
HEAD_BONES = (P + "Neck_05", P + "Head_06", P + "HeadTop_End_07")

ARM_POSES = {
    # style: (left file, right file)
    "Relaxed": ("soldier_arm_left_relaxed.glb", "soldier_arm_right_relaxed.glb"),
    "Gripping": ("soldier_arm_left_grip.glb", "soldier_arm_right_grip.glb"),
    "Pistol": ("soldier_arm_left_grip.glb", "soldier_arm_right_pistol.glb"),
}
STANCE_FILES = {"Crouch": "fp_soldier_crouch.glb", "Prone": "fp_soldier_prone.glb"}


# --- glTF -----------------------------------------------------------------------------------

def read_glb(path):
    data = Path(path).read_bytes()
    if data[:4] != b"glTF":
        raise SystemExit(f"{path} is not a binary glTF")
    offset, doc, binary = 12, None, b""
    while offset < len(data):
        length, kind = struct.unpack_from("<II", data, offset)
        chunk = data[offset + 8: offset + 8 + length]
        offset += 8 + length
        if kind == 0x4E4F534A:
            doc = json.loads(chunk)
        else:
            binary = chunk
    return doc, binary


def accessor(doc, binary, index):
    a = doc["accessors"][index]
    view = doc["bufferViews"][a["bufferView"]]
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
    dtype = np.dtype({5126: "<f4", 5123: "<u2", 5125: "<u4", 5121: "u1"}[a["componentType"]])
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    stride = view.get("byteStride", dtype.itemsize * width)
    rows = np.ndarray((a["count"], width), dtype, binary, start, (stride, dtype.itemsize))
    return rows.astype(np.float64 if dtype.kind == "f" else np.int64)


def local_matrix(node):
    if "matrix" in node:
        return np.array(node["matrix"], float).reshape(4, 4).T
    m = np.eye(4)
    if "rotation" in node:
        m[:3, :3] = Rotation.from_quat(node["rotation"]).as_matrix()
    m[:3, :3] = m[:3, :3] @ np.diag(node.get("scale", [1.0, 1.0, 1.0]))
    m[:3, 3] = node.get("translation", [0.0, 0.0, 0.0])
    return m


def node_worlds(doc):
    world, parent = {}, {}

    def walk(i, above):
        world[i] = above @ local_matrix(doc["nodes"][i])
        for child in doc["nodes"][i].get("children", []):
            parent[child] = i
            walk(child, world[i])

    for root in doc["scenes"][doc.get("scene", 0)]["nodes"]:
        walk(root, np.eye(4))
    return world, parent


# --- the rigged soldier ---------------------------------------------------------------------

DOC, BIN = read_glb(SOURCE)
WORLD, PARENT_NODE = node_worlds(DOC)
NODE = {n.get("name"): i for i, n in enumerate(DOC["nodes"])}
JOINTS = [DOC["nodes"][i]["name"] for i in DOC["skins"][0]["joints"]]
IBM = accessor(DOC, BIN, DOC["skins"][0]["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)

for name in SPINE + sum(ARM.values(), []) + sum(FINGERS.values(), []) + sum(LEG.values(), []):
    if name not in NODE or name not in JOINTS:
        raise SystemExit(f"bone {name!r} is not in {SOURCE.name}: the rig changed, check the names")

TURN = np.diag([-1.0, 1.0, -1.0, 1.0])  # half a turn about y: the file faces +z, the game -z


def rigid_body_frame(name):
    """Bind-pose frame of a joint in body space: rotation (unit axes) and position in metres."""
    m = TURN @ WORLD[NODE[name]]
    frame = np.eye(4)
    frame[:3, :3] = m[:3, :3] / np.linalg.norm(m[:3, 0])
    frame[:3, 3] = m[:3, 3] * SCALE
    return frame


def parent_joint(name):
    up = PARENT_NODE.get(NODE[name])
    return DOC["nodes"][up]["name"] if up is not None and DOC["nodes"][up]["name"] in JOINTS else None


BIND = {name: rigid_body_frame(name) for name in JOINTS}


def bind_local(name):
    return np.linalg.inv(BIND[parent_joint(name)]) @ BIND[name]


def skinned_mesh(mesh_index):
    """Bind-pose vertices of one mesh in body space, with joints, weights and texture keys."""
    prim = DOC["meshes"][mesh_index]["primitives"][0]
    pos = accessor(DOC, BIN, prim["attributes"]["POSITION"])
    joints = accessor(DOC, BIN, prim["attributes"]["JOINTS_0"])
    weights = accessor(DOC, BIN, prim["attributes"]["WEIGHTS_0"])
    mats = np.stack([WORLD[NODE[JOINTS[k]]] @ IBM[k] for k in range(len(JOINTS))])
    h = np.c_[pos, np.ones(len(pos))]
    out = np.zeros((len(pos), 4))
    for c in range(4):
        out += weights[:, c:c + 1] * np.einsum("nij,nj->ni", mats[joints[:, c]], h)
    body = (out @ TURN.T)[:, :3] * SCALE
    uv = np.c_[accessor(DOC, BIN, prim["attributes"]["TEXCOORD_0"]), accessor(DOC, BIN, prim["attributes"]["TEXCOORD_1"])]
    return body, joints, weights, uv, out[:, :3] * SCALE


MESHES = [skinned_mesh(i) for i in range(len(DOC["meshes"]))]


# --- matching the Blender poses to the rig --------------------------------------------------

def correspond(path, side=None):
    """Pairs of (posed vertex in the reference file, bind vertex in body space, joints, weights).

    `side` ("L" or "R") says which arm a one-armed file holds; without it the file must be in
    the soldier's own frame, and each vertex keeps the match on its own side of the body.
    """
    doc, binary = read_glb(path)
    worlds, _ = node_worlds(doc)
    out = []
    for ni, node in enumerate(doc["nodes"]):
        if "mesh" not in node:
            continue
        for prim in doc["meshes"][node["mesh"]]["primitives"]:
            pos = accessor(doc, binary, prim["attributes"]["POSITION"])
            pos = (np.c_[pos, np.ones(len(pos))] @ worlds[ni].T)[:, :3]
            # Both texture sets when the file kept them, so the match is exact; the stance
            # meshes only kept the first.
            uv = accessor(doc, binary, prim["attributes"]["TEXCOORD_0"])
            width = 2
            if "TEXCOORD_1" in prim["attributes"]:
                uv = np.c_[uv, accessor(doc, binary, prim["attributes"]["TEXCOORD_1"])]
                width = 4
            rates = [(cKDTree(m[3][:, :width]).query(uv)[0] < 1e-5).mean() for m in MESHES]
            body, joints, weights, key, model = MESHES[int(np.argmax(rates))]
            tree = cKDTree(key[:, :width])
            for vi, cands in enumerate(tree.query_ball_point(uv, 1e-6)):
                # Mirrored halves share texture space: keep the candidate on the same side.
                # The soldier's left is +x in its file.
                if side is not None:
                    same = [k for k in cands if (model[k, 0] > 0) == (side == "L")]
                else:
                    same = [k for k in cands if np.sign(model[k, 0]) == np.sign(pos[vi, 0]) or abs(pos[vi, 0]) < 0.01]
                cands = same or cands
                if not cands or np.ptp(body[cands], axis=0).max() > 1e-4:
                    continue
                out.append((pos[vi], body[cands[0]], joints[cands[0]], weights[cands[0]]))
    if not out:
        raise SystemExit(f"{path.name}: no vertex matches the rigged soldier")
    return (np.array([o[0] for o in out]), np.array([o[1] for o in out]),
            np.array([o[2] for o in out]), np.array([o[3] for o in out]))


def umeyama(src, dst):
    ms, md = src.mean(0), dst.mean(0)
    u, s, vt = np.linalg.svd((dst - md).T @ (src - ms) / len(src))
    d = np.eye(3)
    d[2, 2] = np.sign(np.linalg.det(u @ vt))
    r = u @ d @ vt
    scale = (s * np.diag(d)).sum() / (((src - ms) ** 2).sum() / len(src))
    return scale, r, md - scale * r @ ms


def fit_pose(reference, free, sample=900):
    """Bone frames (body space) that make the rig's skinning reproduce `reference`.

    `free` lists the bones to solve, parents first; the first is solved as a free frame, the
    others as rotations about their bind offset. Returns the frames and the fit error.
    """
    posed_ref, bind, joints, weights = reference
    columns = [JOINTS.index(n) for n in free]
    mass = sum(np.where(joints == k, weights, 0).sum(1) for k in columns)
    use = np.nonzero(mass > 0.98)[0]
    if len(use) > sample:
        use = np.random.default_rng(7).choice(use, sample, replace=False)
    target, bind, joints, weights = posed_ref[use], bind[use], joints[use], weights[use]
    root = free[0]
    owned = ((joints == JOINTS.index(root)) & (weights > 0.9)).any(1)
    _, r0, t0 = umeyama(bind[owned], target[owned])
    start = np.eye(4)
    start[:3, :3], start[:3, 3] = r0, t0
    root_frame = start @ BIND[root]

    def frames(x):
        out = {root: np.eye(4)}
        out[root][:3, :3] = Rotation.from_rotvec(x[:3]).as_matrix()
        out[root][:3, 3] = x[3:6]
        for i, name in enumerate(free[1:]):
            local = bind_local(name).copy()
            local[:3, :3] = local[:3, :3] @ Rotation.from_rotvec(x[6 + 3 * i: 9 + 3 * i]).as_matrix()
            out[name] = out[parent_joint(name)] @ local
        return out

    # Each bone with enough vertices of its own starts from its own rigid fit.
    x0 = [Rotation.from_matrix(root_frame[:3, :3]).as_rotvec(), root_frame[:3, 3]]
    current = {root: root_frame}
    for name in free[1:]:
        k = JOINTS.index(name)
        mine = ((joints == k) & (weights > 0.8)).any(1)
        local = bind_local(name)
        turn = np.zeros(3)
        if mine.sum() >= 6:
            _, r, t = umeyama(bind[mine], target[mine])
            guess = np.eye(4)
            guess[:3, :3], guess[:3, 3] = r, t
            rel = np.linalg.inv(current[parent_joint(name)]) @ guess @ BIND[name]
            turn = Rotation.from_matrix(local[:3, :3].T @ rel[:3, :3]).as_rotvec()
        x0.append(turn)
        moved = local.copy()
        moved[:3, :3] = local[:3, :3] @ Rotation.from_rotvec(turn).as_matrix()
        current[name] = current[parent_joint(name)] @ moved

    homogeneous = np.c_[bind, np.ones(len(bind))]
    skin = [(JOINTS[k], np.linalg.inv(BIND[JOINTS[k]]), np.where(joints == k, weights, 0).sum(1))
            for k in sorted(set(joints.ravel())) if JOINTS[k] in free]

    def residual(x):
        f = frames(x)
        out = np.zeros((len(bind), 3))
        for name, inverse, w in skin:
            out += w[:, None] * (homogeneous @ (f[name] @ inverse).T)[:, :3]
        return (out - target).ravel()

    result = least_squares(residual, np.concatenate(x0), max_nfev=600)
    error = np.linalg.norm(result.fun.reshape(-1, 3), axis=1)
    return frames(result.x), error


def check_scale():
    """The arms were baked at the rig's scale: a free-scale fit of the right arm agrees."""
    posed, bind, joints, weights = correspond(MODELS / ARM_POSES["Gripping"][1], "R")
    k = JOINTS.index(ARM["R"][1])
    mine = ((joints == k) & (weights > 0.95)).any(1)
    scale, _, _ = umeyama(bind[mine] / SCALE, posed[mine])
    if abs(scale - SCALE) > 0.002:
        raise SystemExit(f"arm meshes are at scale {scale:.4f}, expected {SCALE}")
    return scale


# --- output ---------------------------------------------------------------------------------

def quat(m):
    q = Rotation.from_matrix(m[:3, :3]).as_quat()  # x, y, z, w
    return q if q[3] >= 0 else -q


def f(v):
    return f"{v:.6f}"


def vec(v):
    return "[" + ", ".join(f(x) for x in v) + "]"


def main():
    scale = check_scale()
    report = [f"arm meshes fitted at scale {scale:.4f} (rig uses {SCALE})"]

    driven = SPINE + ARM["L"] + FINGERS["L"] + ARM["R"] + FINGERS["R"] + LEG["L"] + LEG["R"]
    index = {name: i for i, name in enumerate(driven)}

    # Hand frames and finger rotations for every grip style.
    styles = {}
    for style, (left_file, right_file) in ARM_POSES.items():
        for side, file in (("L", left_file), ("R", right_file)):
            hand = ARM[side][3]
            frames, error = fit_pose(correspond(MODELS / file, side), [hand] + FINGERS[side])
            report.append(f"{style:9} {side} from `{file}`: max error {error.max() * 1000:.1f} mm")
            fingers = [quat(np.linalg.inv(frames[parent_joint(n)]) @ frames[n]) for n in FINGERS[side]]
            styles[(style, side)] = (frames[hand], fingers)

    # Crouch and prone: every spine, shoulder and leg bone.
    stance_bones = SPINE[:5] + [ARM["L"][0], ARM["R"][0]] + LEG["L"] + LEG["R"]
    stances = {"Stand": {n: BIND[n] for n in stance_bones}}
    for stance, file in STANCE_FILES.items():
        frames, error = fit_pose(correspond(MODELS / file), stance_bones)
        report.append(f"{stance:9} from `{file}`: rms {np.sqrt((error ** 2).mean()) * 1000:.1f} mm")
        # The stance meshes are in the file's own frame (facing +z): turn them into body space.
        stances[stance] = {name: TURN @ frame for name, frame in frames.items()}

    # From body space to the glTF space of the node above the hips (`_rootJoint`).
    above = WORLD[NODE[parent_joint_node(SPINE[0])]]
    to_body = np.diag([SCALE, SCALE, SCALE, 1.0]) @ TURN @ above
    root_scale = np.linalg.norm(to_body[:3, 0])
    root_turn = to_body[:3, :3] / root_scale
    root_shift = to_body[:3, 3]

    eye_body = (TURN[:3, :3] @ np.array(EYE_MODEL))
    pouch_body = (TURN[:3, :3] @ np.array(POUCH_MODEL))
    head = BIND[SPINE[5]]
    spine2 = BIND[SPINE[3]]
    eye_in_head = np.linalg.inv(head) @ np.r_[eye_body, 1.0]
    pouch_in_chest = np.linalg.inv(spine2) @ np.r_[pouch_body, 1.0]
    sole = min(m[0][:, 1].min() for m in MESHES)

    lines = [
        "//! The player soldier's skeleton and calibrated poses. Generated by",
        "//! `tools/build_soldier_rig.py` from `assets/models/soldier/soldier.glb` and the arm and",
        "//! stance meshes fitted in Blender; do not edit by hand, run the tool again.",
        "//!",
        "//! Body space: metres, feet on y = 0, x to the right, -z forward (the player's own frame).",
        "//! Quaternions are `[x, y, z, w]`.",
        "//!",
    ]
    lines += [f"//! {line}" for line in report]
    lines += [
        "",
        "#![allow(clippy::unreadable_literal, clippy::excessive_precision)]",
        "",
        "/// One bone the game drives: its exact glTF node name, its parent in [`BONES`] and its",
        "/// bind pose relative to that parent.",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct BoneDef {",
        "    pub name: &'static str,",
        "    pub parent: Option<usize>,",
        "    /// Offset from the parent joint, in the parent's frame, in body metres.",
        "    pub offset: [f32; 3],",
        "    /// Rotation relative to the parent (the glTF node's own rotation).",
        "    pub rotation: [f32; 4],",
        "    /// Bind pose in body space.",
        "    pub bind_position: [f32; 3],",
        "    pub bind_rotation: [f32; 4],",
        "}",
        "",
        f"/// Uniform size of the soldier in the game (the arm meshes were fitted at this size).",
        f"pub const SCALE: f32 = {f(SCALE)};",
        "/// Body space to the frame of `_rootJoint`, the node right above the hips:",
        "/// `local = ROOT_TURN⁻¹ · (body - ROOT_SHIFT) / ROOT_SCALE`.",
        f"pub const ROOT_TURN: [f32; 4] = {vec(quat(root_turn))};",
        f"pub const ROOT_SCALE: f32 = {f(root_scale)};",
        f"pub const ROOT_SHIFT: [f32; 3] = {vec(root_shift)};",
        "/// Lowest point of the boots below the bind-pose origin, in metres.",
        f"pub const SOLE: f32 = {f(sole)};",
        "/// The eyes, in the head bone's frame.",
        f"pub const EYE_IN_HEAD: [f32; 3] = {vec(eye_in_head[:3])};",
        "/// Where the left palm takes a magazine from the chest rig, in the upper spine's frame.",
        f"pub const POUCH_IN_CHEST: [f32; 3] = {vec(pouch_in_chest[:3])};",
        "",
        f"pub const BONE_COUNT: usize = {len(driven)};",
        "pub const BONES: [BoneDef; BONE_COUNT] = [",
    ]
    for name in driven:
        up = parent_joint(name)
        local = bind_local(name) if up in index else BIND[name]
        lines.append(
            f"    BoneDef {{ name: \"{name}\", parent: {('Some(' + str(index[up]) + ')') if up in index else 'None'}, "
            f"offset: {vec(local[:3, 3])}, rotation: {vec(quat(local))}, "
            f"bind_position: {vec(BIND[name][:3, 3])}, bind_rotation: {vec(quat(BIND[name]))} }},"
        )
    lines.append("];")
    lines.append("")

    def idx(name):
        return index[name]

    lines += [
        "/// Indices into [`BONES`].",
        f"pub const HIPS: usize = {idx(SPINE[0])};",
        f"pub const SPINE: [usize; 3] = [{idx(SPINE[1])}, {idx(SPINE[2])}, {idx(SPINE[3])}];",
        f"pub const NECK: usize = {idx(SPINE[4])};",
        f"pub const HEAD: usize = {idx(SPINE[5])};",
        "/// Shoulder (collar bone), upper arm, forearm, hand; left then right.",
        f"pub const ARMS: [[usize; 4]; 2] = [[{', '.join(str(idx(n)) for n in ARM['L'])}], [{', '.join(str(idx(n)) for n in ARM['R'])}]];",
        "/// Thumb, index, middle, ring and pinky, three joints each; left then right.",
        f"pub const FINGERS: [[usize; 15]; 2] = [[{', '.join(str(idx(n)) for n in FINGERS['L'])}], [{', '.join(str(idx(n)) for n in FINGERS['R'])}]];",
        "/// Thigh, shin, foot, toes; left then right.",
        f"pub const LEGS: [[usize; 4]; 2] = [[{', '.join(str(idx(n)) for n in LEG['L'])}], [{', '.join(str(idx(n)) for n in LEG['R'])}]];",
        "",
        "/// A calibrated hand: where the hand bone sits in hand space (palm centre at the origin,",
        "/// fingers toward -z, arm toward +z, the frame every `HandPlacement` uses) and the finger",
        "/// joints' rotations relative to their parents.",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct HandCalibration {",
        "    pub position: [f32; 3],",
        "    pub rotation: [f32; 4],",
        "    pub fingers: [[f32; 4]; 15],",
        "}",
        "",
    ]
    for style in ARM_POSES:
        for side, label in (("L", "LEFT"), ("R", "RIGHT")):
            frame, fingers = styles[(style, side)]
            lines.append(f"pub const {style.upper()}_{label}: HandCalibration = HandCalibration {{")
            lines.append(f"    position: {vec(frame[:3, 3])},")
            lines.append(f"    rotation: {vec(quat(frame))},")
            lines.append("    fingers: [")
            for q in fingers:
                lines.append(f"        {vec(q)},")
            lines.append("    ],")
            lines.append("};")
    lines += [
        "",
        "/// A whole-body stance: the hips in body space, and the spine, collar bones and legs as",
        "/// rotations relative to their parents (the same order as [`STANCE_BONES`]).",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct StancePose {",
        "    pub hips_position: [f32; 3],",
        "    pub hips_rotation: [f32; 4],",
        f"    pub locals: [[f32; 4]; {len(stance_bones) - 1}],",
        "}",
        "",
        f"pub const STANCE_BONES: [usize; {len(stance_bones) - 1}] = [{', '.join(str(idx(n)) for n in stance_bones[1:])}];",
    ]
    for stance, frames in stances.items():
        lines.append(f"pub const {stance.upper()}: StancePose = StancePose {{")
        lines.append(f"    hips_position: {vec(frames[stance_bones[0]][:3, 3])},")
        lines.append(f"    hips_rotation: {vec(quat(frames[stance_bones[0]]))},")
        lines.append("    locals: [")
        for name in stance_bones[1:]:
            local = np.linalg.inv(frames[parent_joint(name)]) @ frames[name]
            lines.append(f"        {vec(quat(local))},")
        lines.append("    ],")
        lines.append("};")
    OUT_RS.write_text("\n".join(lines) + "\n")
    print("\n".join(report))
    print(f"wrote {OUT_RS.relative_to(ROOT)}")
    write_player_glb()


def parent_joint_node(name):
    return DOC["nodes"][PARENT_NODE[NODE[name]]]["name"]


def write_player_glb():
    """Copies the soldier, moving every head and neck triangle into `fp_head_*` nodes."""
    doc = json.loads(json.dumps(DOC))
    binary = bytearray(BIN)
    head = [JOINTS.index(n) for n in HEAD_BONES]
    holder = PARENT_NODE[next(i for i, n in enumerate(doc["nodes"]) if "skin" in n)]
    moved = 0
    for node_index, node in list(enumerate(doc["nodes"])):
        if "mesh" not in node or "skin" not in node:
            continue
        mesh = doc["meshes"][node["mesh"]]
        prim = mesh["primitives"][0]
        joints = accessor(DOC, BIN, prim["attributes"]["JOINTS_0"])
        weights = accessor(DOC, BIN, prim["attributes"]["WEIGHTS_0"])
        triangles = accessor(DOC, BIN, prim["indices"]).reshape(-1, 3)
        dominant = joints[np.arange(len(joints)), weights.argmax(1)]
        on_head = np.isin(dominant, head)
        head_tris = on_head[triangles].all(1)
        if not head_tris.any():
            continue
        moved += int(head_tris.sum())
        if head_tris.all():
            # All of it (the visor): an empty mesh left behind makes the glTF loader panic.
            node["name"] = f"fp_head_{node_index}"
            continue
        for keep, target in ((~head_tris, prim), (head_tris, None)):
            data = triangles[keep].astype("<u4").tobytes()
            while len(binary) % 4:
                binary.append(0)
            doc["bufferViews"].append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data), "target": 34963})
            binary.extend(data)
            doc["accessors"].append({"bufferView": len(doc["bufferViews"]) - 1, "componentType": 5125,
                                     "count": int(keep.sum() * 3), "type": "SCALAR"})
            if target is not None:
                target["indices"] = len(doc["accessors"]) - 1
            else:
                head_prim = dict(prim)
                head_prim["indices"] = len(doc["accessors"]) - 1
                doc["meshes"].append({"name": mesh.get("name", "mesh") + "_head", "primitives": [head_prim]})
                doc["nodes"].append({"name": f"fp_head_{node_index}", "mesh": len(doc["meshes"]) - 1, "skin": node["skin"]})
                doc["nodes"][holder].setdefault("children", []).append(len(doc["nodes"]) - 1)
    while len(binary) % 4:
        binary.append(0)
    doc["buffers"][0]["byteLength"] = len(binary)
    doc["asset"]["generator"] = "RadDead tools/build_soldier_rig.py"
    blob = json.dumps(doc, separators=(",", ":")).encode()
    blob += b" " * (-len(blob) % 4)
    total = 12 + 8 + len(blob) + 8 + len(binary)
    OUT_GLB.write_bytes(struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(blob), b"JSON") + blob
                        + struct.pack("<I4s", len(binary), b"BIN\0") + bytes(binary))
    print(f"wrote {OUT_GLB.relative_to(ROOT)}: {moved} head and neck triangles in fp_head_* nodes")


if __name__ == "__main__":
    main()
