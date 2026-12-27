#!/usr/bin/env python3
"""Pictures of an interior or of the prison yard straight from the Python models, without the game.

    python tools/interiors/render.py prison|compound|houses|civic|before [filter] [--kit map_kit.glb]
        --top out.png                      plan from above, everything over 2 m cut away
        --eye u,y,v,yaw,pitch out.png      70 degrees wide, 960 x 540; y is the eye's height, angles in
                                           degrees: yaw 0 looks toward -v (the back wall), 90 toward -u,
                                           180 toward +v (the front door); pitch below 0 looks down
        --sheet out.png                    the plan and one automatic view per Space (filter by name)
        --at u,v,width                     for --top: only this square, for the yard

The first Area that fits `filter` (its node, host or one of its Spaces) is drawn with its building.
`before` draws the buildings of an existing map (see check.py). The light is even and bright on purpose.
"""
import argparse
import importlib
import io
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

sys.path[:0] = [str(Path(__file__).resolve().parents[1])]
from fix_buildings import KIT, RADIUS, to_world    # noqa: E402
from glb_edit import Glb    # noqa: E402
from interiors import check    # noqa: E402

CUT = 2.0


class Kit:
    """Meshes, materials and pictures of a map kit."""

    def __init__(self, path):
        self.glb, self.seen = Glb(path), {}
        self.glb.bin = bytes(self.glb.bin)
        self.nodes = {n["name"]: n["mesh"] for n in self.glb.doc["nodes"] if "mesh" in n}

    def material(self, name):
        """(texture as linear RGBA or None, factor, double sided, kind): kind is OPAQUE, MASK or BLEND."""
        if name not in self.seen:
            doc = self.glb.doc
            m = next((m for m in doc["materials"] if m.get("name") == name), None)
            if m is None:    # new since this kit was built
                from world_textures import TEXTURES
                picture, m = TEXTURES[name](), {"alphaMode": "MASK" if name == "RD_decor" else "OPAQUE"}
            else:
                index, picture = m.get("pbrMetallicRoughness", {}).get("baseColorTexture"), None
                if index:
                    view = doc["bufferViews"][doc["images"][doc["textures"][index["index"]]["source"]]["bufferView"]]
                    start = view.get("byteOffset", 0)
                    picture = Image.open(io.BytesIO(self.glb.bin[start:start + view["byteLength"]]))
            if picture is not None:
                picture = np.asarray(picture.convert("RGBA"), np.float32) / 255
                picture = np.dstack([picture[..., :3] ** 2.2, picture[..., 3]])
            factor = np.array(m.get("pbrMetallicRoughness", {}).get("baseColorFactor", (1, 1, 1, 1)), np.float32)
            self.seen[name] = picture, factor, m.get("doubleSided", False), m.get("alphaMode") or "OPAQUE"
        return self.seen[name]

    def mesh(self, node):
        """[(material, corners (n, 3, 3), uv (n, 3, 2), colour (n, 3, 3))]"""
        out = []
        for prim in self.glb.doc["meshes"][self.nodes[node]]["primitives"]:
            a, t = self.glb.primitive_arrays(prim)
            colour = a["COLOR_0"][:, :3] if "COLOR_0" in a else np.ones_like(a["POSITION"])
            out.append((self.glb.doc["materials"][prim["material"]]["name"], a["POSITION"][t], a["TEXCOORD_0"][t], colour[t]))
        return out


def model_mesh(m):
    out = []
    for mat, (pos, _, uv, colour, tris) in m.parts.items():
        t = np.array(tris)
        out.append((mat, np.concatenate(pos)[t], np.concatenate(uv)[t], np.concatenate(colour)[t][..., :3]))
    return out


def moved(mesh, u=0.0, v=0.0, yaw=0.0, y=0.0):
    out = []
    for mat, pos, uv, colour in mesh:
        a, b = to_world(u, v, yaw, pos[..., 0], pos[..., 2])
        out.append((mat, np.stack([a, pos[..., 1] + y, b], -1), uv, colour))
    return out


def block(boxes, colour, faces="+x -x +y -y +z -z"):
    """Plain boxes (u0, u1, v0, v1, base, top) as a mesh."""
    from world_kit import Model
    m = Model(ground=False)
    skip = " ".join(f for f in ("+x", "-x", "+y", "-y", "+z", "-z") if f not in faces.split())
    for u0, u1, v0, v1, base, top in boxes:
        m.box("plain", u0, base, v0, u1, top, v1, colour, skip)
    return model_mesh(m) if boxes else []


# --- drawing ------------------------------------------------------------------------------------

def near_clip(tri, attr, low):
    """Cuts the triangles at depth `low`. `tri` (n, 3, 3) in camera space, `attr` (n, 3, k)."""
    ahead = tri[..., 2] > low
    n = ahead.sum(1)
    keep, cut = n == 3, np.flatnonzero((n > 0) & (n < 3))
    new_t, new_a = [], []
    for i in cut:
        rows, poly = np.c_[tri[i], attr[i]], []
        for a, b in zip(rows, rows[[1, 2, 0]]):
            if a[2] > low:
                poly.append(a)
            if (a[2] > low) != (b[2] > low):
                poly.append(a + (b - a) * (low - a[2]) / (b[2] - a[2]))
        for k in range(1, len(poly) - 1):
            p = np.array([poly[0], poly[k], poly[k + 1]])
            new_t.append(p[:, :3])
            new_a.append(p[:, 3:])
    if not new_t:
        return tri[keep], attr[keep]
    return np.concatenate([tri[keep], new_t]), np.concatenate([attr[keep], new_a])


def draw(kit, meshes, eye, axes, size, focal=None, scale=None, low=0.05, cull=True):
    """A picture (h, w, 3) of `meshes`. `axes`: the camera's right, up and forward as rows.
    `focal` (pixels) for a perspective view, or `scale` (pixels per metre) for a plan."""
    w, h = size
    depth = np.zeros((h, w)) if focal else np.full((h, w), -1e9)    # the larger the nearer: 1/z, or -z in a plan
    image = np.full((h, w, 3), 0.55 if focal else 0.02, np.float32)
    glass = []
    order = sorted(meshes, key=lambda m: m[0] != "plain" and kit.material(m[0])[3] == "BLEND")
    for mat, pos, uv, colour in order:
        texture, factor, double, kind = (None, np.ones(4), True, "OPAQUE") if mat == "plain" else kit.material(mat)
        n = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
        n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
        light = 1.7 * (0.55 + 0.25 * np.abs(n[:, 1]) + 0.13 * np.abs(n[:, 0]) + 0.05 * n[:, 1])
        attr = np.concatenate([uv, colour * light[:, None, None] * factor[:3]], 2)
        cam = (pos - eye) @ np.asarray(axes, float).T
        if cull and not double:
            front = (n * (eye - pos[:, 0])).sum(1) > 0 if focal else n @ axes[2] < 0
            cam, attr = cam[front], attr[front]
        cam, attr = near_clip(cam, attr, low)
        if not len(cam):
            continue
        k = focal / cam[..., 2] if focal else np.full(cam.shape[:2], float(scale))
        x, y = w / 2 + cam[..., 0] * k, h / 2 - cam[..., 1] * k
        inv = 1 / cam[..., 2] if focal else np.ones(cam.shape[:2])
        near_ = inv if focal else -cam[..., 2]
        x0, x1 = np.ceil(x.min(1) - 0.5).clip(0), np.floor(x.max(1) - 0.5).clip(max=w - 1)
        y0, y1 = np.ceil(y.min(1) - 0.5).clip(0), np.floor(y.max(1) - 0.5).clip(max=h - 1)
        area = (x[:, 1] - x[:, 0]) * (y[:, 2] - y[:, 0]) - (x[:, 2] - x[:, 0]) * (y[:, 1] - y[:, 0])
        attr = attr * inv[..., None]
        for t in np.flatnonzero((x0 <= x1) & (y0 <= y1) & (np.abs(area) > 1e-9)):
            a, b, c, d = int(x0[t]), int(x1[t]) + 1, int(y0[t]), int(y1[t]) + 1
            px, py = np.arange(a, b) + 0.5, np.arange(c, d)[:, None] + 0.5
            (xa, xb, xc), (ya, yb, yc), s = x[t], y[t], 1 / area[t]
            e1 = ((xc - px) * (ya - py) - (xa - px) * (yc - py)) * s
            e2 = ((xa - px) * (yb - py) - (xb - px) * (ya - py)) * s
            e0 = 1 - e1 - e2
            z = e0 * near_[t, 0] + e1 * near_[t, 1] + e2 * near_[t, 2]
            hit = (e0 >= 0) & (e1 >= 0) & (e2 >= 0) & (z > depth[c:d, a:b])
            if not hit.any():
                continue
            f0, f1, f2 = e0[hit][:, None], e1[hit][:, None], e2[hit][:, None]
            value = f0 * attr[t, 0] + f1 * attr[t, 1] + f2 * attr[t, 2]
            value /= f0 * inv[t, 0] + f1 * inv[t, 1] + f2 * inv[t, 2]
            tone = value[:, 2:]
            if kind == "BLEND":
                spot = image[c:d, a:b]
                spot[hit] = spot[hit] * 0.75 + tone * 0.25
                continue
            if texture is not None:
                texel = texture[(value[:, 1] % 1 * texture.shape[0]).astype(int) % texture.shape[0], (value[:, 0] % 1 * texture.shape[1]).astype(int) % texture.shape[1]]
                tone = tone * texel[:, :3]
                if kind == "MASK":
                    solid = texel[:, 3] > 0.45
                    hit[hit] = solid
                    tone = tone[solid]
            depth[c:d, a:b][hit] = z[hit]
            image[c:d, a:b][hit] = tone
    return (np.clip(image, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8)


def eye_view(kit, meshes, u, y, v, yaw, pitch, size=(960, 540)):
    a, b = np.radians(yaw), np.radians(pitch)
    ahead = np.array([-np.sin(a) * np.cos(b), np.sin(b), -np.cos(a) * np.cos(b)])
    right = np.array([np.cos(a), 0, -np.sin(a)])
    big = draw(kit, meshes, np.array([u, y, v], float), (right, np.cross(right, ahead), ahead), (size[0] * 2, size[1] * 2), focal=size[0] / np.tan(np.radians(35)))
    return cv2.resize(big, size, interpolation=cv2.INTER_AREA)


def plan_view(kit, meshes, room, y, walls=(), names=(), width=960):
    """From above, cut at `y` + 2 m; `walls` that pass the cut are filled in."""
    u0, u1, v0, v1 = room
    scale = width * 2 / (u1 - u0)
    size = width * 2, int((v1 - v0) * scale)
    caps = []
    for b in check.nine(walls):
        if b[7] < y + CUT < b[8]:
            caps += moved(block([(*b[3:8], y + CUT - 0.01)], (0.12, 0.12, 0.16), "+y"), *b[:3])
    eye = np.array([(u0 + u1) / 2, y + CUT, (v0 + v1) / 2])
    image = draw(kit, meshes + caps, eye, np.array([(1, 0, 0), (0, 0, -1), (0, -1, 0)], float), size, scale=scale, low=0.0, cull=False)
    image = cv2.resize(image, (width, size[1] // 2), interpolation=cv2.INTER_AREA)
    for name, u, v in names:
        at = int((u - u0) * scale / 2) - 4 * len(name), int((v - v0) * scale / 2)
        for thick, tone in ((3, (0, 0, 0)), (1, (255, 240, 120))):
            cv2.putText(image, name, at, cv2.FONT_HERSHEY_SIMPLEX, 0.42, tone, thick, cv2.LINE_AA)
    return image


def save(path, image):
    """A PNG under 400 kB: fewer colours, then fewer pixels."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    picture = Image.fromarray(image)
    for colours, share in ((256, 1), (128, 1), (64, 1), (64, 0.8), (48, 0.65), (32, 0.5), (32, 0.35)):
        small = picture.resize((int(picture.width * share), int(picture.height * share)), Image.LANCZOS)
        small.quantize(colours, dither=Image.Dither.NONE).save(path, optimize=True)
        if path.stat().st_size < 400_000 or "sheet" in path.name and small.width <= 960:
            break
    print(f"{path} {small.width}x{small.height} {path.stat().st_size // 1000} kB")


# --- what to draw -------------------------------------------------------------------------------

class Scene:
    """An Area with everything round it: `meshes`, `walls` for the plan, its spaces and free floor."""

    def __init__(self, module, pattern, kit):
        self.kit, self.yard = kit, module == "compound"
        old = module == "before"
        self.yard |= old and pattern in ("compound", "yard")
        if old:
            areas = [] if self.yard else check.before(kit_assets(kit), pattern)
        else:
            areas = importlib.import_module(f"interiors.{module}").areas()
        fits = [a for a in areas if pattern in (a.node + " " + a.host).lower()] or [a for a in areas if any(pattern in s.name for s in a.spaces)]
        if not fits and not self.yard:
            sys.exit(f"nothing in {module} fits '{pattern}'")
        self.area, self.areas = fits[0] if fits else None, fits
        self.spot = (0.0, 0.0, 0.0)
        if self.yard:
            self.build_yard(areas, old)
            return
        a = self.area
        if old:
            self.meshes = [part for n in (a.host, "Int_" + a.host.removesuffix("_slab")) if n in kit.nodes for part in moved(kit.mesh(n), y=0.1 if n.startswith("Int_R") else 0.0)]
        else:
            self.meshes = host_mesh(kit, a.host) + model_mesh(a.model)
        self.boxes = [b for b in list(a.solid) + list(a.shell)]
        self.walls = [b for n, b in enumerate(a.solid) if n in a.built or old and is_wall(b)] + [b for b in a.shell if is_wall(b)]

    def build_yard(self, areas, old):
        from world_landmarks import prison_block, prison_tower
        kit, house = self.kit, (0.0, check.HOUSE_V, 0.0)
        if old:
            self.walls = []
            self.meshes = kit.mesh("Sc_riot") + moved(kit.mesh("Lm_prison"), *house)
            tower = kit.mesh("Lm_prison_tower")
            self.boxes = list(check.prison_wall())
        else:
            from world_scenes import riot
            scene, self.walls = riot(), []
            self.meshes = model_mesh(scene.m) + moved(model_mesh(prison_block()[0]), *house)
            tower = model_mesh(prison_tower()[0])
            self.boxes = list(check.prison_wall()) + list(scene.solid)
            for a in areas:
                for s in a.spots or [(0.0, 0.0, 0.0)]:
                    s = tuple(s) + (0.0,) * (3 - len(s))
                    self.meshes += moved(model_mesh(a.model), *s)
                    turned = [tuple(b) for b in check.nine(a.solid, s)]
                    self.boxes += turned
                    self.walls += [turned[n] for n in a.built]
        for u in (-check.YARD_U, check.YARD_U):
            for v in (-check.YARD_V, check.YARD_V):
                self.meshes += moved(tower, u, v, y=9.0)
        self.meshes += block([(*b[:4], 0.0, b[5]) for b in check.prison_wall()], (0.3, 0.29, 0.27), "+x -x +z -z +y")
        self.meshes += block([(-130, 130, -110, 130, -0.5, 0.0)], (0.12, 0.105, 0.08), "+y")
        self.boxes += [tuple(b) for b in check.nine(prison_block()[1], house)]
        self.walls += check.prison_wall()
        if self.area and self.area.spots:
            s = tuple(self.area.spots[0])
            self.spot = s + (0.0,) * (3 - len(s))

    def spaces(self, pattern):
        if not self.area:
            return []
        return [s for s in self.area.spaces if pattern in s.name.lower()] or self.area.spaces

    def plan(self, y, at=None, pattern=""):
        if at:
            u, v, wide = at
            return plan_view(self.kit, self.meshes, (u - wide / 2, u + wide / 2, v - wide / 2, v + wide / 2), y, self.walls)
        if self.yard:
            return plan_view(self.kit, self.meshes, (-110, 110, -95, 95), y + 10, self.walls)
        here = [s for s in self.area.spaces if abs(s.y - y) < 0.01]
        room = min(s.u0 for s in here) - 0.6, max(s.u1 for s in here) + 0.6, min(s.v0 for s in here) - 0.6, max(s.v1 for s in here) + 0.6
        return plan_view(self.kit, self.meshes, room, y, self.walls, [(s.name, (s.u0 + s.u1) / 2, (s.v0 + s.v1) / 2) for s in here])

    def look(self, space, size=(960, 540)):
        """From the free spot farthest from the room's middle, toward the middle."""
        us, vs = np.arange(space.u0 + 0.15, space.u1, 0.2), np.arange(space.v0 + 0.15, space.v1, 0.2)
        boxes = check.nine(self.boxes)
        a, b = to_world(*self.spot, us[:, None], vs[None, :])
        free = np.ones(a.shape, bool)
        for box in check.band(boxes, space.y + 0.35, space.y + 1.9):
            p, q = check.to_local(*box[:3], a, b)
            free &= ~((p > box[3] - RADIUS) & (p < box[4] + RADIUS) & (q > box[5] - RADIUS) & (q < box[6] + RADIUS))
        mid = (space.u0 + space.u1) / 2, (space.v0 + space.v1) / 2
        far = np.where(free, np.hypot(us[:, None] - mid[0], vs[None, :] - mid[1]), -1)
        i, k = np.unravel_index(int(far.argmax()), far.shape)
        (u, v), (cu, cv) = to_world(*self.spot, us[i], vs[k]), to_world(*self.spot, *mid)
        return eye_view(self.kit, self.meshes, u, space.y + 1.6, v, np.degrees(np.arctan2(u - cu, v - cv)), -10, size)

    def sheet(self, pattern):
        spaces = self.spaces(pattern)
        level = spaces[0].y if spaces else 0.0
        if self.yard and self.area:
            wide = max([max(abs(c) for c in (s.u0, s.u1, s.v0, s.v1)) for s in spaces] or [8.0]) * 2.4
            rows = [self.plan(level, (*self.spot[:2], wide))]
        else:
            rows = [self.plan(y) for y in sorted({s.y for s in spaces} or {0.0})]
        views = []
        for s in spaces:
            view = self.look(s, (480, 270))
            cv2.putText(view, s.name, (8, 20), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (0, 0, 0), 3, cv2.LINE_AA)
            cv2.putText(view, s.name, (8, 20), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (255, 240, 120), 1, cv2.LINE_AA)
            views.append(view)
        if len(views) % 2:
            views.append(np.zeros((270, 480, 3), np.uint8))
        return np.concatenate(rows + [np.concatenate(pair, 1) for pair in zip(views[::2], views[1::2])])


def is_wall(b):
    return b[-1] - b[-2] > 1.5 and min(b[-5] - b[-6], b[-3] - b[-4]) < 0.5    # 6 numbers or 9


def kit_assets(kit):
    return kit.path.parents[2]


def host_mesh(kit, host):
    """The building's own mesh: from its maker where the makers changed it, else from the kit."""
    if host == "Lm_prison":
        from world_landmarks import prison_block
        return model_mesh(prison_block()[0])
    names = [n for n in (host, host + "_slab") if n in kit.nodes]
    if not names:
        print(f"warning: '{host}' is not in the kit, only the furniture is drawn")
    return kit.mesh(names[0]) if names else []


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("module", choices=("prison", "compound", "houses", "civic", "before"))
    p.add_argument("filter", nargs="?", default="")
    p.add_argument("--kit", type=Path)
    p.add_argument("--top")
    p.add_argument("--eye", nargs=2, metavar=("U,Y,V,YAW,PITCH", "OUT"))
    p.add_argument("--sheet")
    p.add_argument("--at")
    argv = sys.argv[1:]    # argparse takes "-3,1.6,..." for an option
    for n, word in enumerate(argv[:-1]):
        if word in ("--eye", "--at") and argv[n + 1].startswith("-"):
            argv[n + 1] = " " + argv[n + 1]
    a = p.parse_args(argv)
    path = a.kit or (check.BEFORE / "models" / "map" / "map_kit.glb" if a.module == "before" else KIT)
    kit = Kit(path)
    kit.path = Path(path).resolve()
    pattern = a.filter.lower()
    scene = Scene(a.module, pattern, kit)
    spaces = scene.spaces(pattern)
    if a.top:
        save(a.top, scene.plan(spaces[0].y if spaces else 0.0, tuple(map(float, a.at.split(","))) if a.at else None))
    if a.eye:
        save(a.eye[1], eye_view(kit, scene.meshes, *map(float, a.eye[0].split(","))))
    if a.sheet:
        save(a.sheet, scene.sheet(pattern))
    if not (a.top or a.eye or a.sheet):
        p.error("say --top, --eye or --sheet")


if __name__ == "__main__":
    main()
