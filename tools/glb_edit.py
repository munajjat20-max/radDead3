"""Small helpers to read, change and write binary glTF files (the map kit, the roads).

Used by `tools/fix_buildings.py` and `tools/rebuild_roads.py`. Needs numpy.
"""

import json
import struct
from pathlib import Path

import numpy as np

COMPONENT = {5126: "<f4", 5123: "<u2", 5125: "<u4", 5121: "u1"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


class Glb:
    """A glTF document and its binary chunk, with new data appended at the end."""

    def __init__(self, path):
        data = Path(path).read_bytes()
        if data[:4] != b"glTF":
            raise SystemExit(f"{path} is not a binary glTF")
        offset = 12
        self.doc, self.bin = None, bytearray()
        while offset < len(data):
            length, kind = struct.unpack_from("<II", data, offset)
            chunk = data[offset + 8: offset + 8 + length]
            offset += 8 + length
            if kind == 0x4E4F534A:
                self.doc = json.loads(chunk)
            else:
                self.bin = bytearray(chunk)

    def read(self, index):
        a = self.doc["accessors"][index]
        view = self.doc["bufferViews"][a["bufferView"]]
        dtype = np.dtype(COMPONENT[a["componentType"]])
        width = WIDTH[a["type"]]
        start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        stride = view.get("byteStride", dtype.itemsize * width)
        rows = np.ndarray((a["count"], width), dtype, bytes(self.bin), start, (stride, dtype.itemsize))
        return rows.astype(np.float64 if dtype.kind == "f" else np.int64)

    def add(self, array, kind, target=None):
        """Appends `array` as a new accessor and returns its index."""
        array = np.asarray(array)
        if kind == "SCALAR":
            data = array.astype("<u4").reshape(-1)
            component, gltf_type, count = 5125, "SCALAR", len(data)
        else:
            data = array.astype("<f4")
            component, gltf_type, count = 5126, kind, len(array)
        while len(self.bin) % 4:
            self.bin.append(0)
        view = {"buffer": 0, "byteOffset": len(self.bin), "byteLength": data.nbytes}
        if target:
            view["target"] = target
        self.bin.extend(data.tobytes())
        self.doc["bufferViews"].append(view)
        accessor = {"bufferView": len(self.doc["bufferViews"]) - 1, "componentType": component, "count": count, "type": gltf_type}
        if kind == "VEC3":
            accessor["min"] = data.min(0).tolist()
            accessor["max"] = data.max(0).tolist()
        self.doc["accessors"].append(accessor)
        return len(self.doc["accessors"]) - 1

    def node(self, name):
        for i, n in enumerate(self.doc["nodes"]):
            if n.get("name") == name:
                return i
        raise KeyError(name)

    def primitive_arrays(self, prim):
        """Every vertex attribute of a primitive and its triangles."""
        attrs = {k: self.read(v) for k, v in prim["attributes"].items()}
        tris = self.read(prim["indices"]).reshape(-1, 3)
        return attrs, tris

    def set_primitive(self, prim, attrs, tris):
        for name, values in attrs.items():
            kind = {2: "VEC2", 3: "VEC3", 4: "VEC4"}[values.shape[1]]
            prim["attributes"][name] = self.add(values, kind, 34962)
        prim["indices"] = self.add(np.asarray(tris).reshape(-1), "SCALAR", 34963)

    def save(self, path):
        while len(self.bin) % 4:
            self.bin.append(0)
        self.doc["buffers"][0]["byteLength"] = len(self.bin)
        blob = json.dumps(self.doc, separators=(",", ":")).encode()
        blob += b" " * (-len(blob) % 4)
        total = 12 + 8 + len(blob) + 8 + len(self.bin)
        Path(path).write_bytes(struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(blob), b"JSON")
                               + blob + struct.pack("<I4s", len(self.bin), b"BIN\0") + bytes(self.bin))


def compact(glb):
    """Drops buffer data no accessor or image uses any more (the old roads)."""
    doc = glb.doc
    used_views = {a["bufferView"] for a in doc["accessors"]}
    used_accessors = set()
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            used_accessors.update(prim["attributes"].values())
            used_accessors.add(prim["indices"])
    used_views = {doc["accessors"][i]["bufferView"] for i in used_accessors} | {img["bufferView"] for img in doc.get("images", []) if "bufferView" in img}
    new_bin = bytearray()
    view_map = {}
    views = []
    for i, view in enumerate(doc["bufferViews"]):
        if i not in used_views:
            continue
        while len(new_bin) % 4:
            new_bin.append(0)
        data = glb.bin[view.get("byteOffset", 0): view.get("byteOffset", 0) + view["byteLength"]]
        v = dict(view)
        v["byteOffset"] = len(new_bin)
        new_bin.extend(data)
        view_map[i] = len(views)
        views.append(v)
    accessor_map = {}
    accessors = []
    for i in sorted(used_accessors):
        a = dict(doc["accessors"][i])
        a["bufferView"] = view_map[a["bufferView"]]
        accessor_map[i] = len(accessors)
        accessors.append(a)
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            prim["attributes"] = {k: accessor_map[v] for k, v in prim["attributes"].items()}
            prim["indices"] = accessor_map[prim["indices"]]
    for img in doc.get("images", []):
        if "bufferView" in img:
            img["bufferView"] = view_map[img["bufferView"]]
    doc["bufferViews"], doc["accessors"] = views, accessors
    glb.bin = new_bin


def clip_polygon(poly, axis, value, keep_below):
    """Sutherland-Hodgman: keeps the part of `poly` (rows of full vertex attributes, position
    first) on one side of the plane `position[axis] = value`."""
    out = []
    n = len(poly)
    for i in range(n):
        a, b = poly[i], poly[(i + 1) % n]
        ina = (a[axis] <= value) if keep_below else (a[axis] >= value)
        inb = (b[axis] <= value) if keep_below else (b[axis] >= value)
        if ina:
            out.append(a)
        if ina != inb:
            t = (value - a[axis]) / (b[axis] - a[axis])
            out.append(a + (b - a) * t)
    return out


def cut_rectangle(attrs, tris, axes, low, high, select):
    """Cuts the rectangle `low..high` on the two position `axes` out of every triangle for which
    `select(triangle positions)` is true. Triangles partly inside are clipped, so the hole has
    exactly that outline. Returns new attributes and triangles, and the area removed."""
    names = list(attrs)
    widths = [attrs[n].shape[1] for n in names]
    stacked = np.concatenate([attrs[n] for n in names], axis=1)
    keep = []
    new_rows = []
    removed = 0.0
    (u, v), (u0, v0), (u1, v1) = axes, low, high
    for tri in tris:
        pos = stacked[tri][:, :3]
        lo, hi = pos.min(0), pos.max(0)
        if not select(pos) or hi[u] <= u0 or lo[u] >= u1 or hi[v] <= v0 or lo[v] >= v1:
            keep.append(tri)
            continue
        poly = [stacked[i] for i in tri]
        pieces = [
            clip_polygon(poly, u, u0, True),
            clip_polygon(poly, u, u1, False),
            clip_polygon(clip_polygon(clip_polygon(poly, u, u0, False), u, u1, True), v, v1, False),
            clip_polygon(clip_polygon(clip_polygon(poly, u, u0, False), u, u1, True), v, v0, True),
        ]
        kept_area = 0.0
        for piece in pieces:
            if len(piece) < 3:
                continue
            for k in range(1, len(piece) - 1):
                a, b, c = piece[0], piece[k], piece[k + 1]
                area = 0.5 * np.linalg.norm(np.cross(b[:3] - a[:3], c[:3] - a[:3]))
                if area < 1e-9:
                    continue
                kept_area += area
                new_rows.append((a, b, c))
        whole = 0.5 * np.linalg.norm(np.cross(pos[1] - pos[0], pos[2] - pos[0]))
        removed += max(0.0, whole - kept_area)
    base = len(stacked)
    extra = np.array([row for tri in new_rows for row in tri]) if new_rows else np.zeros((0, stacked.shape[1]))
    stacked = np.concatenate([stacked, extra]) if len(extra) else stacked
    new_tris = np.array(keep, dtype=np.int64).reshape(-1, 3)
    if new_rows:
        added = np.arange(base, base + 3 * len(new_rows)).reshape(-1, 3)
        new_tris = np.concatenate([new_tris, added])
    out, col = {}, 0
    for name, w in zip(names, widths):
        out[name] = stacked[:, col: col + w]
        col += w
    if "NORMAL" in out:
        lengths = np.linalg.norm(out["NORMAL"], axis=1, keepdims=True)
        out["NORMAL"] = out["NORMAL"] / np.where(lengths > 1e-9, lengths, 1.0)
    return out, new_tris, removed


def box_mesh(boxes, uv_scale=0.5):
    """Positions, normals, texture coordinates and triangles for a list of axis-aligned boxes
    `(x0, y0, z0, x1, y1, z1)`, each face mapped in metres times `uv_scale`."""
    pos, nrm, uv, tris = [], [], [], []
    for x0, y0, z0, x1, y1, z1 in boxes:
        corners = {
            (+1, 0, 0): [(x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (x1, y0, z1)],
            (-1, 0, 0): [(x0, y0, z1), (x0, y1, z1), (x0, y1, z0), (x0, y0, z0)],
            (0, +1, 0): [(x0, y1, z0), (x0, y1, z1), (x1, y1, z1), (x1, y1, z0)],
            (0, -1, 0): [(x0, y0, z1), (x0, y0, z0), (x1, y0, z0), (x1, y0, z1)],
            (0, 0, +1): [(x1, y0, z1), (x1, y1, z1), (x0, y1, z1), (x0, y0, z1)],
            (0, 0, -1): [(x0, y0, z0), (x0, y1, z0), (x1, y1, z0), (x1, y0, z0)],
        }
        for normal, quad in corners.items():
            start = len(pos)
            for p in quad:
                pos.append(p)
                nrm.append(normal)
                axis = int(np.argmax(np.abs(normal)))
                a, b = [k for k in range(3) if k != axis]
                uv.append((p[a] * uv_scale, p[b] * uv_scale))
            tris += [(start, start + 1, start + 2), (start, start + 2, start + 3)]
    return np.array(pos, float), np.array(nrm, float), np.array(uv, float), np.array(tris, np.int64)
