"""The builder every hand-made building and prop of the island comes from.

* `Model`: quads, boxes, cylinders and atlas pictures, collected per material without the faces
  nobody can see, coloured by vertex colours (so four shared materials, `world_textures.py`, serve
  every tint), then written into the map kit as one node.
* `shell`: the outside of a building, with recessed windows, boards, sills, cornices and pipes, on
  the footprint, floors and door of `add_blocks.block`, whose colliders and stairs it keeps.

    python tools/world_kit.py      # self-check
"""
import numpy as np

from world_textures import DECOR, SIGNS, ensure_material

SCALE = {"RD_render": 0.2, "RD_sheet": 0.4, "RD_paving": 0.25}    # texture repeats per metre; 0.4 for the kit's own
WALL, STOREY, GROUND = 0.25, 3.0, 0.06
METAL, DARK, TRIM = (0.42, 0.42, 0.4), (0.16, 0.16, 0.16), (0.6, 0.57, 0.5)


def tint(r, g, b):
    """A colour picked by eye (0 to 255) as a vertex colour over a neutral texture (mean about 0.45
    linear), faded by a third: years of weather, and the game's muted look."""
    linear = [(c / 255) ** 2.2 / 0.45 for c in (r, g, b)]
    grey = 0.21 * linear[0] + 0.72 * linear[1] + 0.07 * linear[2]
    return tuple(c * 0.66 + grey * 0.34 for c in linear)


class Model:
    """Faces by material. Corners near the ground are darker, as if wet and dirty."""

    def __init__(self, ground=True):
        self.parts, self.ground, self.moves = {}, ground, []

    def at(self, u=0.0, y=0.0, v=0.0, yaw=0.0):
        """Everything added inside `with m.at(...)` is turned, then moved."""
        model = self

        class Move:
            def __enter__(self):
                model.moves.append((u, y, v, yaw))

            def __exit__(self, *_):
                model.moves.pop()
        return Move()

    def quad(self, mat, corners, colour=(1, 1, 1), uv=None):
        """Four corners, counter-clockwise from outside."""
        p = np.array(corners, float)
        n = np.cross(p[2] - p[0], p[3] - p[1])
        n = n / np.linalg.norm(n)
        if uv is None:
            across, up = {0: (2, 1), 1: (0, 2), 2: (0, 1)}[int(np.argmax(np.abs(n)))]
            uv = np.c_[p[:, across], -p[:, up]] * SCALE.get(mat, 0.4)
        for u, y, v, yaw in reversed(self.moves):
            c, s = np.cos(yaw), np.sin(yaw)
            turn = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
            p, n = p @ turn.T + (u, y, v), turn @ n
        tone = np.tile([*map(float, colour), 1.0], (4, 1))
        if self.ground:
            tone[:, :3] *= 0.6 + 0.4 * np.clip(p[:, 1:2] / 1.2, 0, 1)
        part = self.parts.setdefault(mat, ([], [], [], [], []))
        base = 4 * len(part[0])
        for store, values in zip(part, (p, np.tile(n, (4, 1)), np.asarray(uv, float), tone)):
            store.append(values)
        part[4].extend([(base, base + 1, base + 2), (base, base + 2, base + 3)])

    def box(self, mat, x0, y0, z0, x1, y1, z1, colour=(1, 1, 1), skip=""):
        """An axis-aligned box; `skip` names the faces nobody sees, e.g. "-y +y"."""
        (x0, x1), (y0, y1), (z0, z1) = sorted((x0, x1)), sorted((y0, y1)), sorted((z0, z1))
        faces = {"+x": [(x1, y0, z1), (x1, y0, z0), (x1, y1, z0), (x1, y1, z1)],
                 "-x": [(x0, y0, z0), (x0, y0, z1), (x0, y1, z1), (x0, y1, z0)],
                 "+y": [(x0, y1, z1), (x1, y1, z1), (x1, y1, z0), (x0, y1, z0)],
                 "-y": [(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)],
                 "+z": [(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)],
                 "-z": [(x1, y0, z0), (x0, y0, z0), (x0, y1, z0), (x1, y1, z0)]}
        for name, corners in faces.items():
            if name not in skip.split():
                self.quad(mat, corners, colour)

    def boxes(self, mat, boxes, colour=(1, 1, 1), skip=""):
        for b in boxes:
            self.box(mat, *b, colour, skip)

    def post(self, mat, u, v, y0, y1, size=0.12, colour=(1, 1, 1), cap=False):
        h = size / 2
        self.box(mat, u - h, y0, v - h, u + h, y1, v + h, colour, "-y" if cap else "-y +y")

    def beam(self, mat, a, b, size=0.08, colour=(1, 1, 1), sides=4, caps=False):
        """A bar from `a` to `b`, any way it runs."""
        a, b = np.array(a, float), np.array(b, float)
        d = (b - a) / np.linalg.norm(b - a)
        side = np.cross(d, (0, 1, 0) if abs(d[1]) < 0.9 else (1, 0, 0))
        side /= np.linalg.norm(side)
        up = np.cross(side, d)
        r = size / 2 * (2 ** 0.5 if sides == 4 else 1)
        ring = [(np.cos(t) * side + np.sin(t) * up) * r for t in (np.arange(sides) * 2 + 1) * np.pi / sides]
        for p, q in zip(ring, ring[1:] + ring[:1]):
            self.quad(mat, [a + q, a + p, b + p, b + q], colour)
        for k in range(0, sides - 2 if caps else 0, 2):
            fan = (ring[0], ring[k + 1], ring[k + 2], ring[(k + 3) % sides])
            self.quad(mat, [a + r for r in fan], colour)
            self.quad(mat, [b + r for r in fan[::-1]], colour)

    def drum(self, mat, u, v, y0, y1, r, colour=(1, 1, 1), sides=10, cap=True, r1=None):
        """An upright cylinder with an even number of sides (a cone when r1 is near 0)."""
        r1 = r if r1 is None else max(r1, 0.01)
        ring = [(np.sin(t), np.cos(t)) for t in np.arange(sides) * 2 * np.pi / sides]
        for (a, b), (c, d) in zip(ring, ring[1:] + ring[:1]):
            self.quad(mat, [(u + a * r, y0, v + b * r), (u + c * r, y0, v + d * r), (u + c * r1, y1, v + d * r1), (u + a * r1, y1, v + b * r1)], colour)
        if cap:
            for k in range(0, sides - 2, 2):
                self.quad(mat, [(u + a * r1, y1, v + b * r1) for a, b in (ring[0], ring[k + 1], ring[k + 2], ring[k + 3])], colour)

    def cell(self, name, corners, colour=(1, 1, 1)):
        """A sign or decor cell stretched over four corners (counter-clockwise from the lower left)."""
        if name in SIGNS:
            k = list(SIGNS).index(name)
            (x, y, w, h), mat, tall = (256 * (k % 2), 32 * (k // 2), 256, 32), "RD_signs", 1024
        else:
            (x, y, w, h), mat, tall = DECOR[name], "RD_decor", 512
        a, b, c, d = (x + 0.7) / 512, (y + 0.7) / tall, (x + w - 0.7) / 512, (y + h - 0.7) / tall
        self.quad(mat, corners, colour, [(a, d), (c, d), (c, b), (a, b)])

    def picture(self, name, u, y, v, w, h, facing="+z", colour=(1, 1, 1)):
        """A cell centred at (u, y, v): on a wall that faces `facing`, or lying flat ("+y")."""
        s, t = w / 2, h / 2
        self.cell(name, {"+z": [(u - s, y - t, v), (u + s, y - t, v), (u + s, y + t, v), (u - s, y + t, v)],
                         "-z": [(u + s, y - t, v), (u - s, y - t, v), (u - s, y + t, v), (u + s, y + t, v)],
                         "+x": [(u, y - t, v + s), (u, y - t, v - s), (u, y + t, v - s), (u, y + t, v + s)],
                         "-x": [(u, y - t, v - s), (u, y - t, v + s), (u, y + t, v + s), (u, y + t, v - s)],
                         "+y": [(u - s, y, v + t), (u + s, y, v + t), (u + s, y, v - t), (u - s, y, v - t)]}[facing], colour)

    def both(self, name, u, y, v, w, h, along="x", colour=(1, 1, 1)):
        """A cell seen from both sides (fences, free-standing boards)."""
        for facing in (("+z", "-z") if along == "x" else ("+x", "-x")):
            d = 0.01 if facing[0] == "+" else -0.01
            self.picture(name, u + d * (along != "x"), y, v + d * (along == "x"), w, h, facing, colour)

    def sheet(self, mat, corners, colour=(1, 1, 1)):
        """A thin sheet seen from both sides (cloth, awnings, flags)."""
        self.quad(mat, corners, colour)
        p = np.array(corners, float)
        n = np.cross(p[2] - p[0], p[3] - p[1])
        self.quad(mat, (p - 0.01 * n / np.linalg.norm(n))[::-1], [c * 0.6 for c in colour])

    def triangles(self):
        return sum(len(p[4]) for p in self.parts.values())

    def points(self):
        return np.concatenate([p for part in self.parts.values() for p in part[0]])

    def write(self, kit, name):
        """Stores the model in the kit as node `name`, replacing one of that name."""
        prims = []
        for mat, (pos, nrm, uv, colour, tris) in self.parts.items():
            prim = {"attributes": {}, "material": ensure_material(kit, mat)}
            kit.set_primitive(prim, {"POSITION": np.concatenate(pos), "NORMAL": np.concatenate(nrm),
                                     "TEXCOORD_0": np.concatenate(uv), "COLOR_0": np.concatenate(colour)}, np.array(tris))
            prims.append(prim)
        doc, mesh = kit.doc, {"name": name, "primitives": prims}
        for node in doc["nodes"]:
            if node.get("name") == name:
                doc["meshes"][node["mesh"]] = mesh
                return
        doc["meshes"].append(mesh)
        doc["nodes"].append({"name": name, "mesh": len(doc["meshes"]) - 1})
        doc["scenes"][doc.get("scene", 0)]["nodes"].append(len(doc["nodes"]) - 1)


def centres(half, spacing, margin):
    """Window centres along a wall of half length `half`."""
    room = half - margin
    n = max(1, int(2 * room // spacing) + 1)
    return np.linspace(-room, room, n) if n > 1 else np.zeros(1)


def shell(m, hx, hz, floors, wall="RD_render", colour=(1, 1, 1), trim=TRIM, base=None, door=(-0.6, 0.6), door_top=2.3,
          window=(1.2, 1.0, 2.3), spacing=3.0, margin=1.6, seed=0, boarded=0.2, broken=0.2, front=None, inner=(0.62, 0.6, 0.55),
          parapet=0.6, blank=(), bands=True):
    """The walls of a building: both skins, openings with reveals, panes, sills and boards, a
    plinth, floor bands, a parapet with a coping, drainpipes. The front is +z. Returns the top.

    `window` is (width, sill, head). `front` lists the ground floor's front openings as (centre,
    width, sill, head, kind); kinds are glass, boards, dark, curtain, shop, shutter, shutter_tag.
    `blank` faces ("+x", "-x", "-z") have no windows."""
    rng = np.random.default_rng(seed)
    base = tuple(c * 0.5 for c in colour) if base is None else base
    roof = GROUND + floors * STOREY
    top = roof + parapet
    jamb = [c * 0.7 for c in trim]
    for face in ("+z", "-z", "+x", "-x"):
        sign = 1 if face[0] == "+" else -1
        out, depth = (hx, hz) if face[1] == "z" else (hz, hx)

        def point(a, y, d):
            """`a` along the wall, left to right from outside; `d` outward from its face."""
            return (a * sign, y, sign * (depth + d)) if face[1] == "z" else (sign * (depth + d), y, -a * sign)

        def across(a0, a1, y0, y1, d):
            return [point(a0, y0, d), point(a1, y0, d), point(a1, y1, d), point(a0, y1, d)]

        def slab(mat, a0, a1, y0, y1, d, c, back=0.0, ends=True):
            """A flat bar on the wall from depth `back` out to `d`."""
            m.quad(mat, across(a0, a1, y0, y1, d), c)
            m.quad(mat, [point(a0, y1, d), point(a1, y1, d), point(a1, y1, back), point(a0, y1, back)], c)
            if y0 > 0.02:
                m.quad(mat, [point(a0, y0, back), point(a1, y0, back), point(a1, y0, d), point(a0, y0, d)], [k * 0.5 for k in c])
            if ends:
                m.quad(mat, [point(a0, y0, back), point(a0, y0, d), point(a0, y1, d), point(a0, y1, back)], c)
                m.quad(mat, [point(a1, y0, d), point(a1, y0, back), point(a1, y1, back), point(a1, y1, d)], c)

        for k in range(floors):
            f = GROUND + k * STOREY
            y0, y1 = (0.0 if k == 0 else f), (f + STOREY if k < floors - 1 else top)
            wins, holes = [], []
            if face == "+z" and k == 0:
                holes.append((door[0], door[1], y0, door_top, "door"))
                wins = [(s * (hx + door[1]) / 2, *window, None) for s in (-1, 1)] if front is None else front
            elif face not in blank:
                wins = [(c, *window, None) for c in centres(out, spacing, margin)]
            for c, w, sill, head, kind in wins:
                if kind is None:    # people boarded up the ground floor
                    roll, low = rng.random(), 0.25 if k == 0 else 0.0
                    kind = "boards" if roll < boarded + low else "dark" if roll < boarded + low + broken else "curtain" if roll > 0.88 else "glass"
                holes.append((c - w / 2, c + w / 2, f + sill, f + head, kind))
            holes.sort()
            for a, b in zip(holes, holes[1:]):
                assert a[1] <= b[0], f"openings overlap on {face}, floor {k}"
            for mat, d, c, lo, hi, end in ((wall, 0.0, colour, -out, out, y1), ("RD_render", -WALL, inner, -out + WALL, out - WALL, f + STOREY)):
                spans, edge = [], lo    # both skins, cut round the openings
                for a0, a1, b, t, _ in holes:
                    spans += [(edge, a0, y0, end), (a0, a1, y0, b), (a0, a1, t, end)]
                    edge = a1
                for a0, a1, b, t in spans + [(edge, hi, y0, end)]:
                    if a1 - a0 > 1e-3 and t - b > 1e-3:
                        m.quad(mat, across(a0, a1, b, t, d)[:: 1 if d == 0 else -1], c)
            for a0, a1, b, t, kind in holes:
                deep = -WALL
                m.quad(wall, [point(a0, b, 0), point(a0, b, deep), point(a0, t, deep), point(a0, t, 0)], jamb)
                m.quad(wall, [point(a1, b, deep), point(a1, b, 0), point(a1, t, 0), point(a1, t, deep)], jamb)
                m.quad(wall, [point(a0, t, 0), point(a0, t, deep), point(a1, t, deep), point(a1, t, 0)], [c * 0.6 for c in jamb])
                if kind == "door":
                    slab("RD_render", a0 - 0.18, a0, 0.0, t + 0.18, 0.06, trim)
                    slab("RD_render", a1, a1 + 0.18, 0.0, t + 0.18, 0.06, trim)
                    slab("RD_render", a0, a1, t, t + 0.18, 0.06, trim, ends=False)
                    continue
                m.quad(wall, [point(a0, b, 0), point(a1, b, 0), point(a1, b, deep), point(a0, b, deep)], jamb)
                pane = -0.14
                if kind in ("glass", "shop"):
                    m.quad("Glass", across(a0, a1, b, t, pane))
                    m.quad("Glass", across(a0, a1, b, t, pane)[::-1])
                    n = 2 if kind == "glass" else max(1, int(round((a1 - a0) / 1.5)))
                    half = b + (t - b) * 0.62
                    bars = [(e - 0.035, e + 0.035, b, t) for e in np.linspace(a0, a1, n + 1)[1:-1]] + [(a0, a1, half - 0.035, half + 0.035)]
                    for bar in bars:
                        m.quad("RD_render", across(*bar, pane + 0.02), trim)
                        m.quad("RD_render", across(*bar, pane - 0.02)[::-1], trim)
                else:
                    name = "boards_x" if kind == "boards" and rng.random() < 0.4 else kind
                    m.cell(name, across(a0, a1, b, t, pane))
                    m.quad("RD_render", across(a0, a1, b, t, pane - 0.01)[::-1], (0.16, 0.15, 0.14))
                if b - y0 > 0.3:
                    slab("RD_render", a0 - 0.1, a1 + 0.1, b - 0.1, b, 0.09, trim)
        for a0, a1 in ([(-out, door[0] - 0.18), (door[1] + 0.18, out)] if face == "+z" else [(-out - 0.05, out + 0.05)]):
            slab(wall, a0, a1, 0.0, 0.45, 0.05, base, ends=False)
        for k in range(1, floors if bands else 0):
            slab("RD_render", -out - 0.06, out + 0.06, GROUND + k * STOREY - 0.2, GROUND + k * STOREY, 0.06, trim, ends=False)
        slab("RD_render", -out - 0.07, out + 0.07, roof - 0.12, roof + 0.02, 0.07, trim, ends=False)
        slab("RD_render", -out - 0.13, out + 0.13, top, top + 0.14, 0.13, trim, -WALL - 0.04, ends=False)
        m.quad(wall, across(-out + WALL, out - WALL, roof, top, -WALL)[::-1], [c * 0.8 for c in colour])
        if face in ("+x", "-x"):
            x, _, z = point(out - 0.35, 0, 0.08)
            m.post("RD_sheet", x, z, 0.0, roof, 0.12, METAL)
            m.post("RD_sheet", x, z, roof - 0.3, roof, 0.26, METAL, True)
    return top


def roof_plant(m, hx, hz, roof, seed=0, tank=True):
    """What stands on a flat roof: a stair head, air units, a water tank on legs, a duct, a mast."""
    rng = np.random.default_rng(seed)
    x, z = -hx + 0.6, -hz + 0.6
    m.box("RD_render", x, roof, z, x + 2.4, roof + 2.2, z + 2.2, (0.62, 0.6, 0.55), "-y")
    m.box("RD_render", x - 0.12, roof + 2.2, z - 0.12, x + 2.52, roof + 2.36, z + 2.32, DARK)
    m.picture("door_steel", x + 1.2, roof + 1.0, z + 2.21, 0.9, 2.0)
    for u, v in ((hx - 1.7, hz - 1.7), (hx - 1.7, hz - 3.7))[: 2 if hz > 4.5 else 1]:
        m.box("RD_render", u - 0.7, roof + 0.1, v - 0.5, u + 0.7, roof + 1.05, v + 0.5, METAL, "-y")
        m.picture("vent", u, roof + 0.6, v + 0.51, 0.8, 0.8)
        m.picture("vent", u, roof + 1.06, v, 0.8, 0.8, "+y")
    m.beam("RD_render", (hx - 2.4, roof + 0.35, hz - 1.7), (x + 1.2, roof + 0.35, hz - 1.7), 0.3, METAL)
    if tank:
        u, v = hx - 1.7, -hz + 1.7
        for a in (-0.7, 0.7):
            for b in (-0.7, 0.7):
                m.post("RD_render", u + a, v + b, roof, roof + 1.4, 0.1, DARK)
        m.drum("RD_render", u, v, roof + 1.4, roof + 3.1, 1.0, (0.3, 0.33, 0.31), cap=False)
        m.drum("RD_render", u, v, roof + 3.1, roof + 3.5, 1.06, (0.22, 0.24, 0.23), cap=False, r1=0.0)
    u = rng.uniform(-0.5, 0.8)
    m.post("RD_render", u, 0.0, roof, roof + 3.4, 0.06, DARK)
    for k in range(3):
        m.beam("RD_render", (u - 0.5 + k * 0.1, roof + 3.2 - k * 0.35, 0.0), (u + 0.5 - k * 0.1, roof + 3.2 - k * 0.35, 0.0), 0.04, DARK)


def main():
    def least(m, centre):
        """How far outward the worst face looks, seen from `centre`."""
        worst = 9.0
        for pos, nrm, _, _, tris in m.parts.values():
            p, t = np.concatenate(pos), np.array(tris)
            n = np.cross(p[t[:, 1]] - p[t[:, 0]], p[t[:, 2]] - p[t[:, 0]])
            assert (n * np.concatenate(nrm)[t[:, 0]]).sum(1).min() > -1e-9, "winding and normal disagree"
            worst = min(worst, ((p - centre) * np.concatenate(nrm)).sum(1).min())
        return worst

    m = Model()
    m.box("RD_render", 0, 0, 0, 1, 1, 1)
    assert m.triangles() == 12 and least(m, (0.5, 0.5, 0.5)) > 0.49, "box"
    m = Model()
    m.drum("RD_render", 0, 0, 0, 1, 1)
    assert least(m, (0, 0.5, 0)) > 0.4, "drum"
    m = Model()
    m.beam("RD_render", (-1, -1, -1), (1, 1, 1), 0.2, caps=True)
    assert least(m, (0, 0, 0)) > 0.09, "beam"
    m = Model()
    with m.at(2, 0, 0, np.pi / 2):
        m.picture("clinic", 0, 1, 1, 2, 0.4)
    assert abs(m.points()[:, 0].min() - 3) < 1e-6, "+z turned by 90 degrees faces +x"
    m = Model()
    top = shell(m, 4, 4, 3)
    assert abs(top - 9.66) < 1e-6 and np.abs(m.points()[:, (0, 2)]).max() < 4.3, "the shell leaves its plot"
    print("ok, a three-storey shell is", m.triangles(), "triangles")


if __name__ == "__main__":
    main()
