"""The built things of the concept map that are not houses: the tunnel through the range, the
runway and helipad, the prison wall and the harbour jetties. Each adds its mesh to the road
file and returns its colliders as `map_solids.csv` rows (cx, cz, hx, hz, yaw, base, height).
"""
import numpy as np

import concept
from glb_edit import box_mesh
from grow_island import CELL, SPAWN

COLOURS = {"concrete": (0.30, 0.29, 0.27), "tunnel_dark": (0.07, 0.07, 0.07), "asphalt": (0.04, 0.04, 0.045),
           "paint": (0.65, 0.65, 0.6), "lamp": (1.0, 0.75, 0.4), "timber": (0.12, 0.08, 0.04),
           "yellow": (0.5, 0.36, 0.03), "taxiway": (0.055, 0.055, 0.06), "red_lamp": (1.0, 0.12, 0.05)}


def material(glb, name):
    mats = glb.doc.setdefault("materials", [])
    for i, m in enumerate(mats):
        if m.get("name") == name:
            return i
    m = {"name": name, "pbrMetallicRoughness": {"baseColorFactor": [*COLOURS[name], 1.0], "metallicFactor": 0.0,
                                                "roughnessFactor": 0.95}}
    if name in ("lamp", "red_lamp"):
        m["emissiveFactor"] = list(COLOURS[name])
    mats.append(m)
    return len(mats) - 1


def add_mesh(glb, name, colour, pos, nrm, uv, tris):
    prim = {"attributes": {}, "material": material(glb, colour)}
    glb.set_primitive(prim, {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv}, tris)
    glb.doc["meshes"].append({"name": name, "primitives": [prim]})
    glb.doc["nodes"].append({"name": name, "mesh": len(glb.doc["meshes"]) - 1})
    glb.doc["scenes"][0]["nodes"].append(len(glb.doc["nodes"]) - 1)


def boxes(glb, name, colour, items):
    """`items` are (x0, y0, z0, x1, y1, z1)."""
    add_mesh(glb, name, colour, *box_mesh(items))


def solid(x0, y0, z0, x1, y1, z1):
    return [(x0 + x1) / 2, (z0 + z1) / 2, (x1 - x0) / 2, (z1 - z0) / 2, 0.0, y0, y1 - y0]


def tunnel(glb, row, z_axis, cols, floor, covered, natural_strip, shoulders):
    x = lambda c: c * CELL - SPAWN[0]
    at = lambda xx: float(np.interp(xx, x(cols), floor))
    half = CELL / 2                       # the flat floor, between two rows of the heightfield
    wide = 1.5 * CELL                     # as far as the trench reaches, each side
    height = 6.0
    colliders, shell, dark, lamps = [], [], [], []
    start, end = x(covered[0] - 1), x(covered[-1] + 1)
    edges = np.linspace(start, end, int((end - start) // 30) + 2)
    for x0, x1 in zip(edges, edges[1:]):
        lo, hi = sorted((at(x0), at(x1)))
        for side in (-1, 1):
            z0, z1 = sorted((z_axis + side * half, z_axis + side * (half + 0.8)))
            colliders.append(solid(x0, lo - 1.0, z0, x1, hi + height, z1))
            dark.append((x0, lo - 1.0, z0, x1, hi + height, z1))
        dark.append((x0, hi + height, z_axis - half - 0.8, x1, hi + height + 0.6, z_axis + half + 0.8))
        # The mountain over the bore: walked under from inside, a wall to anything on the ridge.
        near = (x(cols) >= x0 - CELL) & (x(cols) <= x1 + CELL)
        top = max(float(shoulders[:, near].max()), hi + height) + 3.0
        colliders.append(solid(x0, hi + height, z_axis - wide - 1.0, x1, top, z_axis + wide + 1.0))
    for xx in np.arange(start + 8.0, end - 4.0, 24.0):
        for side in (-1, 1):
            z = z_axis + side * (half - 0.08)
            lamps.append((xx, at(xx) + 4.2, z - 0.07, xx + 1.4, at(xx) + 4.5, z + 0.07))
    for mouth, col, out in ((start, covered[0], -1), (end, covered[-1], 1)):
        f = at(mouth)
        crown = max(float(natural_strip[:, col - cols[0]].max()), f + height + 1.5) + 1.0
        x0, x1 = sorted((mouth, mouth + out * 1.5))
        for side in (-1, 1):              # the two piers of the portal face
            z0, z1 = sorted((z_axis + side * half, z_axis + side * (wide + 1.0)))
            shell.append((x0, f - 1.0, z0, x1, crown, z1))
            colliders.append(solid(x0, f - 1.0, z0, x1, crown, z1))
        shell.append((x0, f + height, z_axis - half, x1, crown, z_axis + half))   # lintel
        a, b = sorted((mouth, x(col)))    # sides and roof over the gap in the drawn ground
        for side in (-1, 1):
            z0, z1 = sorted((z_axis + side * wide, z_axis + side * (wide + 1.0)))
            shell.append((a, f - 1.0, z0, b, crown, z1))
        shell.append((a, crown - 0.6, z_axis - wide, b, crown, z_axis + wide))
    boxes(glb, "tunnel_portals", "concrete", shell)
    boxes(glb, "tunnel_bore", "tunnel_dark", dark)
    boxes(glb, "tunnel_lamps", "lamp", lamps)
    return colliders


def airport(glb, land, a, b):
    """Taxiway, its links, the apron and the hangars' aprons south of the runway, threshold stripes,
    taxiway lines and edge lights. Offsets are metres along the runway from `a` (s) and south of
    its middle (o); `add_landmarks.py` puts the buildings and planes in the same frame."""
    d = (b - a) / np.linalg.norm(b - a)
    n = np.array([-d[1], d[0]])
    length = float(np.linalg.norm(b - a))
    at = lambda s, o: a + d * s + n * o
    strip(glb, "taxiway", "taxiway", land, at(40, 80), at(length - 20, 80), 16.0, 0.12)
    for k, s in enumerate((40.0, length - 20.0, length - 100.0)):
        strip(glb, f"taxiway_link_{k}", "taxiway", land, at(s, 17), at(s, 100 if k == 2 else 87), 15.0, 0.121)
    strip(glb, "apron", "asphalt", land, at(length - 185, 140), at(length - 15, 140), 80.0, 0.122)
    strip(glb, "hangar_apron", "taxiway", land, at(length - 390, 107), at(length - 235, 107), 30.0, 0.123)
    strip(glb, "taxiway_line", "yellow", land, at(40, 80), at(length - 20, 80), 0.4, 0.17)
    for end, way in ((0.0, 1.0), (length, -1.0)):
        for k in range(-5, 6):
            if k:
                strip(glb, f"threshold_{int(end)}_{k}", "paint", land, at(end + way * 6, k * 2.8), at(end + way * 36, k * 2.8), 1.4, 0.18)
    lights = []
    for s in np.arange(0.0, length + 0.1, 30.0):
        for o in (-18.5, 18.5):
            p = at(s, o)
            g = float(land(p[0], p[1]))
            lights.append((p[0] - 0.15, g, p[1] - 0.15, p[0] + 0.15, g + 0.45, p[1] + 0.15))
    boxes(glb, "runway_lights", "lamp", lights)
    ends = [at(s, o) for s in (-4.0, length + 4.0) for o in np.arange(-15, 16, 5.0)]
    boxes(glb, "runway_end_lights", "red_lamp", [(p[0] - 0.15, float(land(*p)), p[1] - 0.15, p[0] + 0.15, float(land(*p)) + 0.4, p[1] + 0.15) for p in ends])


def strip(glb, name, colour, land, a, b, width, lift):
    """A flat strip laid on the ground from `a` to `b`."""
    d = (b - a) / np.linalg.norm(b - a)
    n = np.array([-d[1], d[0]])
    along = np.linspace(0, np.linalg.norm(b - a), max(2, int(np.linalg.norm(b - a) / 4) + 1))
    across = np.linspace(-width / 2, width / 2, max(2, int(width / 4) + 1))
    p = (a + d * along[:, None, None] + n * across[None, :, None]).reshape(-1, 2)
    pos = np.c_[p[:, 0], land(p[:, 0], p[:, 1]) + lift, p[:, 1]]
    w, tris = len(across), []
    for i in range(len(along) - 1):
        for k in range(w - 1):
            q = i * w + k
            tris += [(q, q + 1, q + w), (q + 1, q + w + 1, q + w)]
    nrm = np.tile([0.0, 1.0, 0.0], (len(pos), 1))
    add_mesh(glb, name, colour, pos, nrm, p * 0.2, np.array(tris))


def sites(glb, land, runway, pad, prison, half_w, half_d):
    colliders = []
    a, b = runway
    d = (b - a) / np.linalg.norm(b - a)
    strip(glb, "runway", "asphalt", land, a, b, 36.0, 0.12)
    for k, s in enumerate(np.arange(15.0, np.linalg.norm(b - a) - 20.0, 30.0)):
        strip(glb, f"runway_dash_{k}", "paint", land, a + d * s, a + d * (s + 14.0), 1.2, 0.18)
    airport(glb, land, a, b)
    east = np.array([1.0, 0.0])
    strip(glb, "helipad", "asphalt", land, pad - east * 11, pad + east * 11, 22.0, 0.12)
    for k, (off, length, width) in enumerate(((-4.0, 12.0, 1.8), (4.0, 12.0, 1.8))):
        z = np.array([0.0, 1.0])
        strip(glb, f"helipad_h_{k}", "paint", land, pad + east * off - z * length / 2, pad + east * off + z * length / 2, width, 0.18)
    strip(glb, "helipad_h_bar", "paint", land, pad - east * 4, pad + east * 4, 1.8, 0.19)

    # The prison wall, with a gate in the south side and a tower at each corner.
    walls = []
    corners_ = [prison + (sx * half_w, sz * half_d) for sx, sz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for i, (p, q) in enumerate(zip(corners_, corners_[1:] + corners_[:1])):
        length = np.linalg.norm(q - p)
        edges = np.linspace(0, length, int(length // 15) + 2)
        for s0, s1 in zip(edges, edges[1:]):
            if i == 2 and abs((s0 + s1) / 2 - length / 2) < 12.0:
                continue
            u, v = p + (q - p) / length * s0, p + (q - p) / length * s1
            g = land(np.array([u[0], v[0]]), np.array([u[1], v[1]]))
            box = (min(u[0], v[0]) - 0.5, float(g.min()) - 0.5, min(u[1], v[1]) - 0.5,
                   max(u[0], v[0]) + 0.5, float(g.max()) + 5.0, max(u[1], v[1]) + 0.5)
            walls.append(box)
        g = float(land(p[0], p[1]))
        walls.append((p[0] - 3, g - 0.5, p[1] - 3, p[0] + 3, g + 9.0, p[1] + 3))
    boxes(glb, "prison_wall", "concrete", walls)
    colliders += [solid(*w) for w in walls]

    # Jetties in the harbour, each from the shore westwards.
    jetties = []
    for y in (660, 682):
        x_end, z = concept.world((82, y))
        xs = np.arange(x_end, x_end + 420.0, 1.0)
        dry = np.nonzero(land(xs, np.full(len(xs), z)) > 0.9)[0]
        if not len(dry):
            continue
        shore = xs[dry[0]]
        deck = float(land(shore, z)) + 0.2
        jetties.append((x_end, deck - 0.4, z - 3.0, shore + 1.0, deck, z + 3.0))
    if jetties:
        boxes(glb, "jetties", "timber", jetties)
        colliders += [solid(*j) for j in jetties]
    return colliders
