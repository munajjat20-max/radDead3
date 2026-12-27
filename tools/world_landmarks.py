"""The island's landmarks as models (`world_kit.Model`): port, airport, quarry, timber, army, prison.

Each maker returns (Model, colliders as (u0, u1, v0, v1, base, top), rect (u0, u1, v0, v1) of its
plot), in the building frame: u right, v to the front, y up, metres. `add_landmarks.py` places them.
"""
import numpy as np

from add_blocks import WOOD, model
from world_kit import DARK, GROUND, METAL, TRIM, Model, tint

RED, BLUE, GREEN, YELLOW = tint(124, 48, 38), tint(46, 74, 104), tint(62, 92, 70), tint(164, 134, 66)
WHITE, HULL, OLIVE, SAND = tint(200, 200, 190), tint(40, 48, 56), tint(74, 80, 52), tint(134, 122, 96)
TIMBER, BARK, RUST, CONCRETE = tint(134, 114, 90), tint(82, 68, 54), tint(104, 70, 52), (0.62, 0.61, 0.57)
PAINTS = (RED, BLUE, GREEN, YELLOW, RUST, tint(120, 124, 122))


def stop(b, low=None):
    """The collider of a drawn box (x0, y0, z0, x1, y1, z1)."""
    return (b[0], b[3], b[2], b[5], b[1] if low is None else low, b[4])


def container(m, u, v, y, colour, turned=False, open_=False):
    """A 6 m freight container: corrugated sides, frame, doors at +v (+u when turned)."""
    with m.at(u, y, v, np.pi / 2 if turned else 0.0):
        a, d, h = 1.2, 3.0, 2.55
        m.box("RD_sheet", -a, 0.0, -d, a, h, d, colour, "-y +z" if open_ else "-y")
        frame = [c * 0.7 for c in colour]
        for x in (-a, a - 0.12):
            for z in (-d, d - 0.12):
                m.box("RD_render", x - 0.02, 0.0, z - 0.02, x + 0.14, h + 0.02, z + 0.14, frame, "-y")
        if open_:    # looted: dark inside, one door swung wide
            m.box("RD_render", -a + 0.05, 0.02, -d + 0.05, a - 0.05, h - 0.05, d, (0.1, 0.1, 0.1), "+z -z +x -x +y")
            for c in ([(-a + 0.05, 0, -d + 2), (-a + 0.05, 0, d), (-a + 0.05, h, d), (-a + 0.05, h, -d + 2)],
                      [(a - 0.05, 0, d), (a - 0.05, 0, -d + 2), (a - 0.05, h, -d + 2), (a - 0.05, h, d)],
                      [(-a, 0, -d + 2), (a, 0, -d + 2), (a, h, -d + 2), (-a, h, -d + 2)]):
                m.quad("RD_sheet", c, [k * 0.35 for k in colour])
            m.sheet("RD_sheet", [(a, 0.1, d), (a + 0.35, 0.1, d + 1.15), (a + 0.35, h - 0.05, d + 1.15), (a, h - 0.05, d)], colour)
        else:
            for x in (-0.75, -0.35, 0.35, 0.75):    # the locking bars
                m.post("RD_render", x, d + 0.04, 0.15, h - 0.12, 0.05, METAL)
            m.box("RD_render", -0.03, 0.1, d, 0.03, h - 0.08, d + 0.03, DARK, "-z -y")


def containers():
    m, solids = Model(), []
    stacks = ((-4.5, -3, 0), (-4.5, -3, 1), (-1.5, -3, 0), (3, -3, 0), (3, -3, 1), (3, -3, 2), (-3, 4.5, 0), (-3, 4.5, 1), (4.5, 4.5, 0))
    for i, (u, v, level) in enumerate(stacks):
        container(m, u, v, 2.6 * level, PAINTS[(i * 7 + i // 3) % 6], open_=i == 8)
        solids.append((u - 1.2, u + 1.2, v - 3.0, v + 3.0, -0.3 if level == 0 else 2.6 * level, 2.6 * level + 2.55))
    m.picture("port", -3.0, 4.2, 7.56, 2.3, 0.4)
    m.picture("tag_out", -5.72, 1.3, -3.0, 4.0, 1.0, "-x")
    m.picture("papers", 0.4, 0.04, 1.0, 3.0, 2.4, "+y")
    for u, v in ((0.2, 0.2), (0.9, 0.0), (0.5, 0.75)):
        m.drum("RD_render", u, v, 0.0, 0.9, 0.29, BLUE if u < 0.6 else RUST, 8)
    solids.append((-0.1, 1.2, -0.3, 1.05, -0.3, 0.9))
    return m, solids, (-6.5, 6.5, -6.5, 8.0)


def lattice(m, a, b, width, colour, bays, size=0.12):
    """A square lattice boom from `a` to `b` (both in one vertical plane or level)."""
    a, b = np.array(a, float), np.array(b, float)
    d = (b - a) / np.linalg.norm(b - a)
    side = np.cross(d, (0, 1, 0) if abs(d[1]) < 0.9 else (1, 0, 0))
    side /= np.linalg.norm(side)
    up = np.cross(side, d)
    ring = [(s * side + t * up) * width / 2 for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for r in ring:
        m.beam("RD_render", a + r, b + r, size, colour)
    steps = [a + (b - a) * t for t in np.linspace(0, 1, bays + 1)]
    for k, (p, q) in enumerate(zip(steps, steps[1:])):
        for r, s in zip(ring, ring[1:] + ring[:1]):
            m.beam("RD_render", p + (r if k % 2 else s), q + (s if k % 2 else r), size * 0.6, colour, 3)


def crane():
    """A rail-mounted yard crane over a lane of containers, its load still hanging."""
    m = Model()
    legs = [(u - 0.35, 0.0, v - 0.35, u + 0.35, 15.0, v + 0.35) for u in (-4, 4) for v in (-3, 3)]
    m.boxes("RD_render", legs, YELLOW, "-y +y")
    for u in (-4, 4):
        m.box("RD_render", u - 0.5, 0.25, -3.9, u + 0.5, 0.95, 3.9, YELLOW)
        for v in (-3.4, -2.4, 2.4, 3.4):
            m.box("RD_render", u - 0.2, 0.0, v - 0.3, u + 0.2, 0.5, v + 0.3, DARK, "-y")
        m.beam("RD_render", (u, 1.0, -3), (u, 14.5, 3), 0.22, YELLOW)
        m.beam("RD_render", (u, 1.0, 3), (u, 14.5, -3), 0.22, YELLOW)
        lattice(m, (u, 15.6, -7.0), (u, 15.6, 15.0), 1.1, YELLOW, 10, 0.2)
    for v in (-6.5, 3.0, 14.5):
        m.box("RD_render", -4.4, 15.1, v - 0.4, 4.4, 15.9, v + 0.4, YELLOW)
    m.box("RD_render", -1.7, 16.0, 7.6, 1.7, 17.6, 10.4, METAL)
    m.box("RD_render", 2.2, 12.6, 8.2, 3.9, 14.8, 10.2, tint(150, 150, 140))    # the cab
    m.picture("dark", 3.05, 13.7, 10.22, 1.5, 1.3)
    m.picture("dark", 2.18, 13.7, 9.2, 1.7, 1.3, "-x")
    for u in (-0.9, 0.9):
        for v in (7.4, 10.6):
            m.beam("RD_render", (u, 16.0, 9 + (v - 9) * 0.5), (u, 6.2, v), 0.05, DARK, 3)
    m.box("RD_render", -1.2, 6.0, 6.0, 1.2, 6.25, 12.0, YELLOW)
    with m.at(0, 0, 9.0, 0.12):
        container(m, 0, 0, 3.4, RED)
    for k in range(9):    # the ladder up one leg
        m.beam("RD_render", (4.4, 1.0 + k * 1.5, 2.8), (4.4, 1.0 + k * 1.5, 3.2), 0.05, DARK, 3)
    m.picture("danger", 0.0, 15.5, 14.95, 6.0, 0.75)
    return m, [stop(b, -0.3) for b in legs], (-5, 5, -4, 4)


def boat():
    """A small fishing boat, bow toward +v; the water line is at y = 0."""
    m = Model(ground=False)
    ribs = [(-3.0, 1.05, 0.62), (-1.0, 1.3, 0.55), (1.2, 1.25, 0.6), (3.0, 0.8, 0.8), (4.6, 0.05, 1.1)]
    for (v0, w0, h0), (v1, w1, h1) in zip(ribs, ribs[1:]):
        for s in (1, -1):
            c = [(s * w0 * 0.55, -0.5, v0), (s * w0, h0, v0), (s * w1, h1, v1), (s * w1 * 0.4, -0.45, v1)]
            m.quad("RD_render", c if s > 0 else c[::-1], WHITE)
            c = [(s * w0 * 1.02, h0 - 0.2, v0), (s * w0 * 1.02, h0, v0), (s * w1 * 1.02, h1, v1), (s * w1 * 1.02, h1 - 0.2, v1)]
            m.quad("RD_render", c if s > 0 else c[::-1], BLUE)
        m.quad("RD_render", [(-w0, h0 - 0.12, v0), (-w1, h1 - 0.12, v1), (w1, h1 - 0.12, v1), (w0, h0 - 0.12, v0)], TIMBER)
    m.quad("RD_render", [(0.58, -0.5, -3.0), (-0.58, -0.5, -3.0), (-1.05, 0.62, -3.0), (1.05, 0.62, -3.0)], WHITE)
    m.box("RD_render", -0.8, 0.45, -1.9, 0.8, 1.95, -0.2, WHITE, "-y")
    m.box("RD_render", -0.95, 1.95, -2.1, 0.95, 2.05, 0.1, BLUE)
    m.picture("dark", 0, 1.45, -0.19, 1.3, 0.6)
    for u, face in ((0.81, "+x"), (-0.81, "-x")):
        m.picture("dark", u, 1.45, -1.0, 1.0, 0.55, face)
    m.beam("RD_render", (0, 0.5, 0.7), (0, 3.6, 0.5), 0.09, METAL)
    m.beam("RD_render", (0, 1.0, 0.7), (0, 3.0, 2.9), 0.06, METAL)
    m.beam("RD_render", (0, 3.0, 2.9), (0, 0.9, 4.3), 0.02, DARK, 3)
    for v in (1.4, 2.0):
        m.box("RD_render", -0.5, 0.45, v, 0.1, 0.8, v + 0.45, TIMBER, "-y")
    return m, [(-1.3, 1.3, -3.0, 3.0, -0.5, 0.55), (-0.95, 0.95, 3.0, 4.6, -0.4, 0.7), (-0.9, 0.9, -2.0, -0.2, 0.45, 2.0)], (-1.4, 1.4, -3, 4.6)


def dock(length=22.0):
    m, solids = Model(ground=False), []
    rng = np.random.default_rng(5)
    for v in np.arange(-2.0, length - 0.01, 0.5):
        if 4.0 < v < length and rng.random() < 0.05:
            continue    # a plank gone; the collider stays whole
        t = rng.uniform(0.75, 1.15)
        m.box("RD_render", -1.5 + rng.uniform(-0.08, 0.08), -0.12, v + 0.02, 1.5 + rng.uniform(-0.08, 0.08), rng.uniform(-0.02, 0.01), v + 0.47, [c * t for c in TIMBER], "-y")
    for u in (-1.2, 1.2):
        m.box("RD_render", u - 0.1, -0.35, -2.0, u + 0.1, -0.12, length, BARK, "+y")
    for v in np.arange(3.0, length, 5.0):
        for u in (-1.5, 1.5):
            m.drum("RD_render", u, v, -3.0, 0.75, 0.15, BARK, 6)
        m.beam("RD_render", (-1.5, -0.3, v), (1.5, -1.6, v), 0.12, BARK)
        m.beam("RD_render", (1.5, 0.6, v), (1.5, 0.35, v + 2.5), 0.05, SAND, 3)
        if v + 5.0 < length:
            m.beam("RD_render", (1.5, 0.35, v + 2.5), (1.5, 0.6, v + 5.0), 0.05, SAND, 3)
    for u, v, h in ((-1.0, length - 2.0, 0.55), (-1.05, length - 3.0, 0.4), (0.9, 6.0, 0.5)):
        m.box("RD_render", u - 0.35, 0.0, v - 0.35, u + 0.35, h, v + 0.35, TIMBER, "-y")
        m.box("RD_render", u - 0.3, h, v - 0.3, u + 0.3, h + 0.02, v + 0.3, DARK, "-y")
    solids = [(-1.5, 1.5, v, v + 2.0, -0.2, 0.0) for v in np.arange(-2.0, length, 2.0)]
    return m, solids, (-1.6, 1.6, -2, length)


def quarry_plant():
    """A tracked digger beside a crusher with its conveyor and spoil heap."""
    m = Model()
    for u in (-1.3, 1.3):
        m.box("RD_render", u - 0.35, 0.12, -2.2, u + 0.35, 0.85, 2.2, DARK, "")
        for v in np.arange(-1.8, 1.9, 0.72):
            m.box("RD_render", u - 0.38, 0.25, v - 0.22, u + 0.38, 0.68, v + 0.22, METAL, "+y -y")
    m.box("RD_render", -1.0, 0.7, -1.2, 1.0, 1.0, 1.2, DARK, "-y")
    m.box("RD_render", -1.35, 1.0, -1.9, 1.35, 1.95, 0.9, YELLOW)
    m.box("RD_render", -1.35, 1.95, -1.9, 1.35, 2.35, -0.9, YELLOW, "-y")
    m.box("RD_render", -1.3, 1.95, -0.5, -0.1, 3.1, 1.0, YELLOW, "-y")
    for face, u, v, w in (("+z", -0.7, 1.01, 1.0), ("-x", -1.31, 0.25, 1.2), ("+x", -0.09, 0.25, 1.2)):
        m.picture("dark", u, 2.55, v, w, 0.8, face)
    m.beam("RD_render", (0.5, 1.7, 0.8), (0.5, 4.2, 3.4), 0.42, YELLOW)
    m.beam("RD_render", (0.5, 4.3, 3.2), (0.5, 1.4, 5.2), 0.32, YELLOW)
    m.beam("RD_render", (0.35, 1.9, 1.3), (0.35, 3.4, 2.6), 0.14, METAL)
    m.box("RD_render", 0.0, 0.35, 4.9, 1.0, 1.4, 5.9, METAL, "+z")
    m.picture("quarry", -0.0, 1.5, 0.92, 2.4, 0.34)
    x = 7.0    # the crusher: a hopper on legs, a sloping belt, a heap under its end
    for a in (-1.1, 1.1):
        for b in (-8.5, -6.7):
            m.post("RD_render", x + a, b, 0.0, 2.2, 0.22, RUST)
    m.drum("RD_sheet", x, -7.6, 1.2, 3.2, 0.7, RED, 4, False, 2.1)
    m.box("RD_render", x - 0.7, 0.6, -8.2, x + 0.7, 1.4, -7.0, METAL)
    m.beam("RD_render", (x - 0.5, 0.7, -7.0), (x - 0.5, 4.3, 5.4), 0.16, RUST)
    m.beam("RD_render", (x + 0.5, 0.7, -7.0), (x + 0.5, 4.3, 5.4), 0.16, RUST)
    m.sheet("RD_render", [(x - 0.5, 4.35, 5.4), (x + 0.5, 4.35, 5.4), (x + 0.5, 0.75, -7.0), (x - 0.5, 0.75, -7.0)], DARK)
    for v, h in ((-2.6, 1.95), (1.8, 3.2)):
        for a in (-0.6, 0.6):
            m.beam("RD_render", (x + a * 1.5, 0.0, v), (x + a * 0.8, h, v), 0.12, RUST)
    m.drum("RD_foundation", x, 6.0, 0.0, 1.9, 2.6, (1.1, 1.05, 0.95), 8, False, 0.0)
    m.drum("RD_foundation", x - 2.4, 5.0, 0.0, 1.0, 1.6, (0.95, 0.9, 0.82), 6, False, 0.0)
    solids = [(-1.65, 1.65, -2.2, 2.2, -0.3, 2.3), (x - 1.4, x + 1.4, -8.8, -6.4, -0.3, 3.0), (x - 1.5, x + 1.5, 4.6, 7.4, -0.3, 1.3)]
    return m, solids, (-3, 9, -9, 7)


def lumber_yard():
    m, solids = Model(), []
    rng = np.random.default_rng(3)
    for u in (-6.0, 0.0):
        for k, row in enumerate((4, 3, 2)):
            for i in range(row):
                v, y, s = -4 + (i - (row - 1) / 2) * 0.8, 0.38 + k * 0.68, rng.uniform(-0.3, 0.3)
                tone = rng.uniform(0.8, 1.2)
                m.beam("RD_render", (u - 2.5 + s, y, v), (u + 2.5 + s, y, v), 0.8, [c * tone for c in BARK], 6)
                for e, f in ((-2.51, "-x"), (2.51, "+x")):
                    m.quad("RD_render", [(u + s + e, y + 0.27 * a, v + 0.27 * b * (1 if e < 0 else -1)) for a, b in ((-1, -1), (-1, 1), (1, 1), (1, -1))], tint(150, 128, 96))
        for e in (-2.2, 2.2):
            for v in (-5.75, -2.25):
                m.post("RD_render", u + e, v, 0.0, 1.9, 0.14, TIMBER, True)
        solids.append((u - 2.5, u + 2.5, -5.6, -2.4, -0.3, 1.9))
    posts = [(u - 0.15, 0.0, v - 0.15, u + 0.15, 3.0 + (v < 4) * 0.7, v + 0.15) for u in (-8, -4, 0) for v in (2, 7)]
    m.boxes("RD_render", posts, TIMBER, "-y +y")
    m.sheet("RD_sheet", [(-8.6, 2.95, 7.7), (0.6, 2.95, 7.7), (0.6, 3.85, 1.3), (-8.6, 3.85, 1.3)], RUST)
    m.box("RD_render", -6.6, 0.75, 4.1, -1.2, 0.9, 4.9, METAL)    # the saw bench, its blade and a half-cut trunk
    for u in (-6.2, -1.6):
        m.box("RD_render", u - 0.1, 0.0, 4.15, u + 0.1, 0.75, 4.85, DARK, "-y +y")
    m.sheet("RD_render", [(-4.3, 0.9, 4.5), (-3.5, 0.9, 4.5), (-3.65, 1.4, 4.5), (-4.15, 1.4, 4.5)], tint(170, 172, 170))
    m.beam("RD_render", (-3.4, 1.12, 4.5), (-0.6, 1.12, 4.5), 0.48, BARK, 6)
    for k in range(5):    # sawn planks under the roof
        m.box("RD_render", -7.7 + k * 0.04, 0.1 + k * 0.14, 5.6, -5.1 + k * 0.07, 0.2 + k * 0.14, 6.7, TIMBER)
    m.drum("RD_render", -2.0, 6.2, 0.0, 0.6, 1.2, tint(150, 130, 98), 8, False, 0.0)    # sawdust
    solids += [stop(p, -0.3) for p in posts] + [(-6.6, -1.2, 4.1, 4.9, -0.3, 0.9), (-7.7, -5.0, 5.6, 6.7, -0.3, 0.75)]
    return m, solids, (-9, 4, -7, 8)


def sandbags(m, a, b, rows=3, colour=SAND, seed=0):
    """A wall of sandbags from `a` to `b` (u, v), its top ragged. Returns its colliders."""
    rng = np.random.default_rng(seed)
    a, b = np.array(a, float), np.array(b, float)
    length = np.linalg.norm(b - a)
    d = (b - a) / length
    n = max(1, int(round(length / 0.75)))
    with m.at(a[0], 0, a[1], np.arctan2(-d[1], d[0])):
        w = length / n
        for r in range(rows):
            for k in range(n + r % 2):
                if r == rows - 1 and rng.random() < 0.25:
                    continue
                s = max(0.0, k * w - (w / 2 if r % 2 else 0))
                e = min(length, (k + 1) * w - (w / 2 if r % 2 else 0))
                tone = rng.uniform(0.75, 1.15)
                t = [c * tone for c in colour]
                y, j = 0.27 * r, rng.uniform(-0.04, 0.04)
                m.box("RD_render", s + 0.02, y, -0.24 + j, e - 0.02, y + 0.26, 0.24 + j, t, "-y")
    steps = max(1, int(round(length / 1.5)))    # small boxes, so a slanting wall stays thin
    level = abs(d[0]) > 0.999 or abs(d[1]) > 0.999
    out = []
    for k in range(1 if level else steps):
        p, q = a + (b - a) * k / (1 if level else steps), a + (b - a) * (k + 1) / (1 if level else steps)
        lo, hi = np.minimum(p, q) - (0.24 if level else 0.1), np.maximum(p, q) + (0.24 if level else 0.1)
        out.append((lo[0], hi[0], lo[1], hi[1], -0.3, 0.27 * rows))
    return out


def tent(m, u, v, yaw=0.0, colour=OLIVE, cross=False, half=(2.0, 2.6), high=2.4):
    """An army tent: low walls, a sagging ridge, one flap open at the front (+v)."""
    w, d = half
    with m.at(u, 0, v, yaw):
        for s in (1, -1):
            c = [(s * w, 0.0, d), (s * w, 0.0, -d), (s * w, 1.1, -d), (s * w, 1.1, d)]
            m.sheet("RD_render", c if s > 0 else c[::-1], colour)
            for z0, z1, h0, h1 in ((-d, 0.0, high, high - 0.12), (0.0, d, high - 0.12, high)):
                c = [(s * (w + 0.15), 1.05, z1), (s * (w + 0.15), 1.05, z0), (0.0, h0, z0), (0.0, h1, z1)]
                m.sheet("RD_render", c if s > 0 else c[::-1], [k * (1.1 if s > 0 else 0.95) for k in colour])
            m.beam("RD_render", (s * w, 1.1, d), (s * (w + 1.0), 0.0, d + 0.5), 0.03, SAND, 3)
            m.beam("RD_render", (s * w, 1.1, -d), (s * (w + 1.0), 0.0, -d - 0.5), 0.03, SAND, 3)
        m.sheet("RD_render", [(w, 0, -d), (-w, 0, -d), (-w, 1.1, -d), (w, 1.1, -d)], colour)
        m.sheet("RD_render", [(w, 1.1, -d), (-w, 1.1, -d), (-0.01, high, -d), (0.01, high, -d)], colour)
        m.sheet("RD_render", [(-w, 0.0, d), (-0.5, 0.0, d + 0.1), (-0.25, high - 0.25, d), (-w, 1.1, d)], colour)
        m.sheet("RD_render", [(w - 0.35, 0.0, d + 0.5), (w, 0.0, d), (w, 1.1, d), (0.35, high - 0.3, d)], [k * 0.85 for k in colour])
        m.post("RD_render", 0.0, d - 0.1, 0.0, high, 0.08, DARK)
        if cross:
            slope = np.array([(0.35 * w, 1.05 + (high - 1.05) * 0.65), (0.8 * w, 1.05 + (high - 1.05) * 0.2)])
            for s in (1, -1):
                (x0, y1), (x1, y0) = slope
                c = [(s * x1, y0 + 0.05, 0.6), (s * x1, y0 + 0.05, -0.6), (s * x0, y1 + 0.05, -0.6), (s * x0, y1 + 0.05, 0.6)]
                m.cell("cross_red", c if s > 0 else [c[1], c[0], c[3], c[2]])


def crates(m, u, v, n=3, colour=OLIVE, seed=0):
    rng = np.random.default_rng(seed)
    for k in range(n):
        with m.at(u + (k % 2) * 1.0, 0.62 * (k // 2), v + rng.uniform(-0.1, 0.1), rng.uniform(-0.25, 0.25)):
            m.box("RD_render", -0.45, 0.0, -0.32, 0.45, 0.6, 0.32, colour, "-y")
            for x in (-0.3, 0.3):
                m.box("RD_render", x - 0.04, 0.0, -0.34, x + 0.04, 0.62, 0.34, [c * 0.6 for c in colour], "-y")
    return (u - 0.5, u + 1.5 if n > 1 else u + 0.5, v - 0.45, v + 0.45, -0.3, 0.6 * ((n + 1) // 2))


def watchtower(m, u, v, high=5.0):
    legs = [(u + a - 0.12, v + b - 0.12) for a in (-1.5, 1.5) for b in (-1.5, 1.5)]
    for x, z in legs:
        m.box("RD_render", x, 0.0, z, x + 0.24, high + 2.0, z + 0.24, TIMBER, "-y +y")
    for y in (0.4, 2.6):
        for s in (-1, 1):
            m.beam("RD_render", (u - 1.5, y, v + 1.5 * s), (u + 1.5, y + 2.0, v + 1.5 * s), 0.1, TIMBER)
            m.beam("RD_render", (u + 1.5 * s, y, v + 1.5), (u + 1.5 * s, y + 2.0, v - 1.5), 0.1, TIMBER)
    m.box("RD_render", u - 1.9, high, v - 1.9, u + 1.9, high + 0.18, v + 1.9, TIMBER)
    for s in (-1, 1):
        for t in range(3):
            y = high + 0.3 + 0.27 * t
            m.box("RD_render", u - 1.85, y, v + 1.8 * s - 0.06, u + 1.85, y + 0.22, v + 1.8 * s + 0.06, TIMBER)
            m.box("RD_render", u + 1.8 * s - 0.06, y, v - 1.85, u + 1.8 * s + 0.06, y + 0.22, v + 1.85, TIMBER)
    m.sheet("RD_sheet", [(u - 2.2, high + 1.95, v + 2.2), (u + 2.2, high + 1.95, v + 2.2), (u + 2.2, high + 2.5, v - 2.2), (u - 2.2, high + 2.5, v - 2.2)], RUST)
    for a in (-0.25, 0.25):
        m.beam("RD_render", (u + a, 0.0, v + 2.6), (u + a, high + 0.9, v + 1.9), 0.07, TIMBER)
    for k in range(int(high / 0.4)):
        y = 0.35 + k * 0.4
        m.beam("RD_render", (u - 0.25, y, v + 2.6 - 0.7 * y / (high + 0.9)), (u + 0.25, y, v + 2.6 - 0.7 * y / (high + 0.9)), 0.05, TIMBER, 3)
    return [(x, x + 0.24, z, z + 0.24, -0.3, high) for x, z in legs]


def outpost():
    m, solids = Model(), []
    for u, cross in ((-6, False), (0, True), (6, False)):
        tent(m, u, -5.0, colour=OLIVE, cross=cross)
        solids.append((u - 2.0, u + 2.0, -7.6, -2.4, -0.3, 1.8))
    for k, (a, b) in enumerate((((-10.8, -10.0), (10.8, -10.0)), ((-10.8, -9.7), (-10.8, 9.0)), ((10.8, -9.7), (10.8, 9.0)),
                                ((-10.8, 9.0), (-2.6, 9.0)), ((2.6, 9.0), (10.8, 9.0)))):
        solids += sandbags(m, a, b, 4, seed=k)
    solids += watchtower(m, 7.5, 5.5)
    for u in np.arange(-9.6, 9.7, 4.8):
        m.both("wire", u, 1.5, -10.0, 4.8, 0.8)
    for s in (-1, 1):
        m.both("wire", 6.7 * s, 1.5, 9.0, 4.8, 0.8)
        m.box("RD_render", 2.6 * s - 0.5, 0.0, 8.5, 2.6 * s + 0.5, 1.2, 9.5, CONCRETE, "-y")
        solids.append((2.6 * s - 0.5, 2.6 * s + 0.5, 8.5, 9.5, -0.3, 1.2))
    m.beam("RD_render", (-2.2, 1.1, 9.2), (2.9, 3.0, 9.2), 0.14, RED)    # the barrier, left up
    m.picture("check", -4.6, 1.55, 9.32, 3.2, 0.5)
    solids += [crates(m, -7.6, 2.4, 4), crates(m, -4.4, 1.6, 2, seed=2)]
    m.drum("RD_render", 2.2, 1.0, 0.0, 0.9, 0.3, OLIVE, 8)    # the cold fire and what sat round it
    m.picture("papers", -1.5, 0.04, 3.4, 3.4, 2.6, "+y")
    m.picture("blood", 1.4, 0.04, 5.6, 2.0, 2.0, "+y")
    for k in range(6):
        a = k * np.pi / 3
        m.box("RD_foundation", 0.8 * np.sin(a) - 0.16, 0.0, 0.8 * np.cos(a) - 0.16, 0.8 * np.sin(a) + 0.16, 0.22, 0.8 * np.cos(a) + 0.16, (1, 1, 1), "-y")
    m.box("RD_render", -0.4, 0.0, -0.4, 0.4, 0.1, 0.4, (0.05, 0.05, 0.05), "-y")
    return m, solids, (-11.5, 11.5, -11, 10)


def comm_tower():
    m = Model()
    for k in range(10):
        y, w, t = k * 3.0, 2.4 - k * 0.19, 2.4 - (k + 1) * 0.19
        colour = RED if k % 2 else WHITE
        for a, b, c, d in ((-1, -1, 1, -1), (1, -1, 1, 1), (1, 1, -1, 1), (-1, 1, -1, -1)):
            m.beam("RD_render", (a * w, y, b * w), (a * t, y + 3.0, b * t), 0.2, colour)
            m.beam("RD_render", (a * w, y, b * w), (c * t, y + 3.0, d * t), 0.08, colour, 3)
            m.beam("RD_render", (a * t, y + 3.0, b * t), (c * t, y + 3.0, d * t), 0.08, colour, 3)
    m.post("RD_render", 0, 0, 30.0, 35.5, 0.12, METAL)
    m.box("RD_render", -1.1, 26.9, -1.1, 1.1, 27.0, 1.1, METAL)
    for a, y in ((0.4, 25.0), (2.5, 22.0), (4.4, 25.6)):    # the dishes
        with m.at(0, y, 0, a):
            m.beam("RD_render", (0, 0, 0.4), (0, 0, 1.2), 0.1, DARK)
            ring = [(0.75 * np.cos(t), 0.75 * np.sin(t)) for t in np.arange(8) * np.pi / 4]
            for (p, q), (r, s) in zip(ring, ring[1:] + ring[:1]):
                m.sheet("RD_render", [(p, q, 1.45), (r, s, 1.45), (r * 0.15, s * 0.15, 1.15), (p * 0.15, q * 0.15, 1.15)], WHITE)
    hut = (3.5, 0.0, -1.5, 6.5, 2.6, 1.5)
    m.box("RD_render", *hut, CONCRETE, "-y")
    m.box("RD_render", 3.3, 2.6, -1.7, 6.7, 2.78, 1.7, DARK)
    m.picture("door_steel", 4.2, 1.05, 1.51, 0.95, 2.1)
    m.picture("danger", 5.6, 1.7, 1.51, 1.4, 0.24)
    m.picture("vent", 6.51, 1.7, 0.0, 0.8, 0.8, "+x")
    for a in (-1, 1):
        for v in np.arange(-2.5, 2.6, 2.5):
            m.both("fence", 7.0 if a > 0 else -3.0, 1.0, v, 2.5, 2.0, "z")
    legs = [(a * 2.4 - 0.15, a * 2.4 + 0.15, b * 2.4 - 0.15, b * 2.4 + 0.15, -0.3, 3.0) for a in (-1, 1) for b in (-1, 1)]
    return m, legs + [stop(hut, -0.3)] + [(u - 0.05, u + 0.05, -3.75, 3.75, -0.3, 2.0) for u in (-3.0, 7.0)], (-3, 7, -3, 3)


def pier(length=140.0, half=12.0):
    """A concrete container pier: deck, quay, fenders, crane rails, bollards, lamps, lane marks."""
    m = Model(ground=False)
    for v in np.arange(-2.0, length - 1, 14.2):
        e = min(v + 14.2, length)
        m.quad("RD_foundation", [(-half, 0, e), (half, 0, e), (half, 0, v), (-half, 0, v)], (1.25, 1.22, 1.15))
        m.quad("RD_render", [(-half + 0.8, 0.012, v + 0.2), (half - 0.8, 0.012, v + 0.2), (half - 0.8, 0.012, v), (-half + 0.8, 0.012, v)], DARK)
        for s in (1, -1):
            c = [(s * half, -7.0, e), (s * half, -7.0, v), (s * half, 0, v), (s * half, 0, e)]
            m.quad("RD_render", c if s > 0 else c[::-1], CONCRETE)
            m.box("RD_render", s * half, -2.6, v + 6.6, s * (half + 0.45), -0.3, v + 7.6, DARK)
    m.quad("RD_render", [(-half, -7, length), (half, -7, length), (half, 0, length), (-half, 0, length)], CONCRETE)
    for u in (-9.0, 9.0):
        m.box("RD_render", u - 0.15, 0.0, 0.0, u + 0.15, 0.08, length - 1.0, RUST, "-y")
    for s in (-1, 1):
        m.box("RD_render", s * half - 0.2, 0.0, 0.0, s * half + 0.2, 0.22, length, YELLOW, "-y")
        for v in np.arange(6.0, length, 15.0):
            m.drum("RD_render", s * (half - 0.7), v, 0.0, 0.5, 0.24, DARK, 6)
            m.drum("RD_render", s * (half - 0.7), v, 0.5, 0.68, 0.36, DARK, 6)
    lamps = [(-half + 0.87, 0.0, v - 0.13, -half + 1.13, 9.0, v + 0.13) for v in np.arange(20.0, length, 40.0)]
    m.boxes("RD_render", lamps, METAL, "-y")
    for b in lamps:
        v = b[2] + 0.13
        m.beam("RD_render", (-half + 1.0, 8.9, v), (-half + 2.8, 9.3, v), 0.12, METAL)
        m.box("RD_render", -half + 2.3, 9.2, v - 0.3, -half + 3.5, 9.4, v + 0.3, DARK)
        m.picture("hazard", -half + 1.14, 1.1, v, 0.24, 1.0, "+x")
    for v in np.arange(12.0, length - 8, 24.0):
        m.picture("arrow", 5.5, 0.02, v, 1.6, 3.6, "+y")
    return m, [(-half, half, -2.0, length, -0.6, 0.0)] + [stop(b) for b in lamps], (-half, half, -2.0, length)


def sts_crane():
    """A ship-to-shore gantry crane on the pier's rails, its boom out over the ship (+u)."""
    m = Model()
    legs = [(u - 0.5, 0.0, v - 0.5, u + 0.5, 30.0, v + 0.5) for u in (-9.0, 9.0) for v in (-6.0, 6.0)]
    m.boxes("RD_render", legs, BLUE, "-y +y")
    for u in (-9.0, 9.0):
        m.box("RD_render", u - 0.6, 0.5, -7.2, u + 0.6, 1.6, 7.2, BLUE)
        for v in (-6.6, -5.2, 5.2, 6.6):
            m.box("RD_render", u - 0.3, 0.08, v - 0.45, u + 0.3, 0.7, v + 0.45, DARK)
        m.picture("hazard", u + 0.61, 1.05, 0.0, 6.0, 0.8, "+x")
        m.picture("hazard", u - 0.61, 1.05, 0.0, 6.0, 0.8, "-x")
        m.box("RD_render", u - 0.45, 29.2, -6.4, u + 0.45, 30.2, 6.4, BLUE)
    for v in (-6.0, 6.0):
        m.box("RD_render", -9.0, 20.0, v - 0.4, 9.0, 21.1, v + 0.4, BLUE)
        m.beam("RD_render", (-9, 20.4, v), (9, 29.6, v), 0.45, BLUE)
        m.beam("RD_render", (9, 30, v), (3.0, 42.0, v * 0.35), 0.5, BLUE)
        m.beam("RD_render", (-9, 30, v), (3.0, 42.0, v * 0.35), 0.4, BLUE)
    for v in (-2.5, 2.5):
        m.box("RD_render", -20.0, 30.0, v - 0.45, 46.0, 31.4, v + 0.45, BLUE)
        for u in (24.0, 43.0, -18.0):
            m.beam("RD_render", (3.0, 41.8, v * 0.8), (u, 31.4, v), 0.16, DARK, 3)
    m.box("RD_render", 2.4, 41.4, -2.6, 3.6, 42.3, 2.6, BLUE)
    for u in np.arange(-18.0, 45.0, 7.0):
        m.box("RD_render", u - 0.2, 30.4, -2.1, u + 0.2, 31.0, 2.1, BLUE, "+z -z")
    m.box("RD_sheet", -18.5, 31.4, -3.5, -11.5, 35.0, 3.5, tint(150, 152, 146))    # the machine house
    m.picture("port", -15.0, 33.6, 3.52, 6.4, 0.9)
    m.picture("port", -15.0, 33.6, -3.52, 6.4, 0.9, "-z")
    m.box("RD_render", 26.5, 27.4, -1.6, 29.5, 30.0, 1.6, tint(150, 152, 146))
    m.picture("dark", 28.0, 28.6, 1.62, 2.4, 1.4)
    m.picture("dark", 29.52, 28.6, 0.0, 2.6, 1.4, "+x")
    for u in (25.0, 31.0):
        for v in (-1.8, 1.8):
            m.beam("RD_render", (28 + (u - 28) * 0.3, 30.0, v * 0.6), (28 + (u - 28) * 0.35, 14.3, v), 0.07, DARK, 3)
    m.box("RD_render", 26.7, 14.0, -3.0, 29.3, 14.3, 3.0, YELLOW)
    with m.at(28.0, 0, 0):
        container(m, 0, 0, 11.3, GREEN)
    for k in range(5):    # stairs up a leg, flight by flight
        y, s = 1.6 + k * 5.6, 1 if k % 2 else -1
        m.beam("RD_render", (-9.9, y, -s * 2.0 + 4), (-9.9, y + 5.4, s * 2.0 + 4), 0.3, METAL)
        m.box("RD_render", -10.4, y + 5.4, 1.4, -9.5, y + 5.5, 6.6, METAL)
    return m, [stop(b) for b in legs], (-10, 10, -7, 7)


def ship(seed=4):
    """A container ship, bow toward +v, its keel 5 m under the water line (instance at sea level)."""
    rng = np.random.default_rng(seed)
    m = Model(ground=False)
    ribs = [(-39.0, 6.6, 4.4), (-34.0, 8.0, 4.0), (30.0, 8.0, 4.0), (36.0, 6.4, 4.8), (40.5, 3.4, 5.8), (44.5, 0.1, 6.6)]
    for (v0, w0, h0), (v1, w1, h1) in zip(ribs, ribs[1:]):
        for s in (1, -1):
            for y0a, y1a, y0b, y1b, fa, fb, c in ((-5.0, 0.4, -5.0, 0.4, 0.8, 0.94, RED), (0.4, h0, 0.4, h1, 0.94, 1.0, HULL)):
                p = [(s * w0 * fa, y0a, v0), (s * w0 * fb, y1a, v0), (s * w1 * fb, y1b, v1), (s * w1 * fa * (0.75 if v1 > 35 and fa < 0.9 else 1), y0b, v1)]
                m.quad("RD_sheet" if c is HULL else "RD_render", p if s > 0 else p[::-1], c)
            p = [(s * w0, h0, v0), (s * w0, h0 + 1.0, v0), (s * w1, h1 + 1.0, v1), (s * w1, h1, v1)]
            if v1 > 31 or v0 < -35:
                m.sheet("RD_render", p if s > 0 else p[::-1], WHITE)
        m.quad("RD_render", [(-w0, h0, v0), (-w1, h1, v1), (w1, h1, v1), (w0, h0, v0)], RUST)
    m.quad("RD_sheet", [(5.3, -5, -39), (-5.3, -5, -39), (-6.6, 4.4, -39), (6.6, 4.4, -39)], HULL)
    m.picture("port", 0.0, 2.8, -39.03, 8.0, 1.0, "-z")
    m.box("RD_render", -7.0, 4.0, -37.0, 7.0, 12.4, -29.5, WHITE, "-y")    # the house, deck by deck
    for y in (6.6, 9.2, 11.8):
        m.box("RD_render", -7.4, y - 0.15, -37.4, 7.4, y, -29.1, TRIM)
        for u in (-4.6, 0.0, 4.6):
            m.picture("dark", u, y - 1.2, -29.48, 2.6, 0.9)
            m.picture("dark", u, y - 1.2, -37.02, 2.6, 0.9, "-z")
    m.box("RD_render", -9.5, 12.4, -35.0, 9.5, 14.9, -30.4, WHITE)    # the bridge, wing to wing
    for u in np.arange(-8.0, 8.1, 3.2):
        m.picture("dark", u, 13.9, -30.38, 2.9, 1.1)
    m.box("RD_render", -9.8, 14.9, -35.3, 9.8, 15.1, -30.1, TRIM)
    m.box("RD_render", -1.8, 15.1, -37.2, 1.8, 19.5, -34.4, RED, "-y")
    m.box("RD_render", -1.85, 18.0, -37.25, 1.85, 19.0, -34.35, DARK)
    m.beam("RD_render", (0, 15, -32), (0, 22, -32), 0.25, METAL)
    m.beam("RD_render", (-2, 19.6, -32), (2, 19.6, -32), 0.12, METAL)
    m.beam("RD_render", (0, 5.4, 39.0), (0, 13.0, 38.0), 0.3, METAL)
    for v in np.arange(-24.0, 29.0, 6.4):
        for u in (-5.4, -2.7, 0.0, 2.7, 5.4):
            for level in range(rng.integers(1, 4)):
                c = PAINTS[rng.integers(6)]
                m.box("RD_sheet", u - 1.25, 4.0 + 2.6 * level, v - 3.05, u + 1.25, 6.55 + 2.6 * level, v + 3.05, c, "-y")
    with m.at(9.6, 0, 6.0, 0.4):    # one that fell between the hull and the pier, hanging by a corner
        m.beam("RD_sheet", (0, -0.8, -3), (0, 2.2, 3), 2.3, RUST)
    return m, [(-8.0, 8.0, -36.0, 36.0, -5.0, 4.0), (-6.0, 6.0, 36.0, 43.0, -4.5, 4.0), (-7.0, 7.0, -37.0, -29.5, 4.0, 15.0)], (-8, 8, -39, 43)


def shed(w, d, h, rise, skin, roof, way, way_top, seed=0, name=None, frames=True):
    """A pitched steel shed with an opening `way` wide in front: (Model, wall boxes)."""
    m = Model()
    walls = [(-w, 0.0, -d, w, h, -d + 0.3), (-w, 0.0, -d, -w + 0.3, h, d), (w - 0.3, 0.0, -d, w, h, d),
             (-w, 0.0, d - 0.3, -way, h, d), (way, 0.0, d - 0.3, w, h, d), (-way, way_top, d - 0.3, way, h, d)]
    walls = [b for b in walls if b[3] - b[0] > 0.35 or b[5] - b[2] > 0.35]
    m.boxes("RD_sheet", walls, skin, "-y +y")
    m.box("RD_foundation", -w - 0.1, -1.2, -d - 0.1, w + 0.1, 0.04, d + 0.1, (1.0, 0.98, 0.95), "-y +y")
    m.quad("RD_foundation", [(-w, 0.06, d), (w, 0.06, d), (w, 0.06, -d), (-w, 0.06, -d)], (1.0, 0.98, 0.95))
    for s in (1, -1):
        c = [(s * (w + 0.5), h - 0.12, d + 0.5), (s * (w + 0.5), h - 0.12, -d - 0.5), (0.0, h + rise, -d - 0.5), (0.0, h + rise, d + 0.5)]
        m.sheet("RD_sheet", c if s > 0 else c[::-1], roof)
        m.box("RD_render", s * w - 0.06, 0.0, -d - 0.04, s * w + 0.06, h, -d + 0.2, DARK, "-y")
        m.box("RD_render", s * w - 0.06, 0.0, d - 0.2, s * w + 0.06, h, d + 0.05, DARK, "-y")
    for v, flip in ((d, 1), (-d, -1), (d - 0.3, -1), (-d + 0.3, 1)):    # gables, both skins
        c = [(-w, h, v), (w, h, v), (0.01, h + rise, v), (-0.01, h + rise, v)]
        m.quad("RD_sheet", c if flip > 0 else [c[1], c[0], c[3], c[2]], skin)
    m.box("RD_render", -0.5, h + rise - 0.1, -d * 0.7, 0.5, h + rise + 0.6, d * 0.7, METAL, "-y")    # the ridge vent
    for v in np.linspace(-d + 2.0, d - 2.0, 5):    # portal frames inside
        for s in (1, -1):
            m.box("RD_render", s * (w - 0.35), 0.0, v - 0.12, s * (w - 0.65), h, v + 0.12, RUST, "-y +y")
            m.beam("RD_render", (s * (w - 0.5), h - 0.2, v), (0, h + rise - 0.3, v), 0.24, RUST)
    m.box("RD_render", -way - 0.25, 0.0, d, -way, way_top + 0.25, d + 0.14, YELLOW, "-y")
    m.box("RD_render", way, 0.0, d, way + 0.25, way_top + 0.25, d + 0.14, YELLOW, "-y")
    m.box("RD_render", -way, way_top, d, way, way_top + 0.25, d + 0.14, YELLOW)
    if name:
        m.picture(name, 0.0, min(h - 0.5, way_top + 1.1), d + 0.02, 7.5, 0.94)
    return m, walls


def warehouse():
    w, d = 18.0, 9.0
    m, walls = shed(w, d, 7.0, 2.2, tint(118, 130, 128), RUST, 4.0, 5.2, name="port")
    for u, cell in ((-11.0, "shutter"), (11.0, "shutter_tag")):
        m.picture(cell, u, 2.1, d + 0.02, 4.4, 4.2)
        m.box("RD_render", u - 2.6, 0.0, d, u + 2.6, 0.25, d + 0.9, CONCRETE, "-y")
    for u in np.arange(-13.5, 14, 5.4):
        m.picture("dark", u, 5.4, -d - 0.02, 2.6, 1.0, "-z")
    m.picture("door_steel", w + 0.02, 1.1, 4.0, 1.0, 2.2, "+x")
    solids = [stop(b, -0.3) for b in walls] + [(u - 2.6, u + 2.6, d, d + 0.9, -0.3, 0.25) for u in (-11.0, 11.0)] + [(-w, w, -d, d, -0.3, 0.06)]
    for k, (u, v) in enumerate(((-13, -5), (-9, -5), (-13, 1), (9, -5), (13, -5), (13, 1))):    # racks, half empty
        for y in (0.1, 1.8, 3.4):
            m.box("RD_render", u - 1.6, y, v - 0.7, u + 1.6, y + 0.12, v + 0.7, YELLOW)
        for a in (-1.55, 1.55):
            for b in (-0.65, 0.65):
                m.post("RD_render", u + a, v + b, 0.0, 4.6, 0.1, BLUE)
        for j, y in enumerate((0.22, 1.92, 3.52)):
            if (k + j) % 3:
                m.box("RD_render", u - 1.3 + 0.4 * (k % 2), y, v - 0.55, u + 0.2 + 0.3 * j, y + 0.9, v + 0.55, TIMBER, "-y")
        solids.append((u - 1.6, u + 1.6, v - 0.7, v + 0.7, -0.3, 4.6))
    m.picture("papers", 2.0, 0.08, 3.0, 4.0, 3.0, "+y")
    return m, solids, (-w, w, -d, d + 6)


def hangar():
    w, d = 15.0, 13.0
    m, walls = shed(w, d, 8.0, 3.4, tint(126, 134, 122), tint(96, 104, 98), 12.4, 6.6)
    walls = [b for b in walls if b[1] < 1]
    for s in (-1, 1):    # the doors, slid open against the wall
        m.box("RD_sheet", s * 12.4, 0.08, d + 0.16, s * 7.4, 6.5, d + 0.3, tint(150, 128, 66))
        walls.append((min(s * 12.4, s * 7.4), 0.0, d + 0.1, max(s * 12.4, s * 7.4), 6.5, d + 0.35))
    m.picture("terminal", 0.0, 9.0, d + 0.02, 9.0, 1.12)
    m.box("RD_render", -13.6, 0.06, -11.8, -9.0, 1.0, -10.9, TIMBER, "-y")
    m.picture("goods", -11.3, 1.9, -12.66, 4.4, 1.6)
    for k in range(3):
        m.drum("RD_render", 11.0 + k * 0.7, -11.4, 0.06, 0.95, 0.3, (RED, BLUE, RUST)[k], 8)
    solids = [stop(b, -0.3) for b in walls] + [(-w, w, -d, d, -0.3, 0.06), (-13.6, -9.0, -11.8, -10.9, -0.3, 1.0), (10.7, 12.7, -11.7, -11.1, -0.3, 0.95)]
    return m, solids, (-w, w, -d, d)


def control_tower():
    m = Model()
    m.drum("RD_render", 0, 0, 0.0, 15.8, 2.7, tint(176, 174, 162), 8, False, 2.2)
    for y in (4.5, 8.5, 12.0):
        m.picture("dark", 0.0, y, 2.62 - y * 0.03, 0.9, 1.4)
    m.box("RD_render", -2.9, 0.0, 1.4, 2.9, 3.0, 3.6, tint(140, 140, 132), "-y")
    m.picture("door_steel", 0.0, 1.1, 3.61, 1.0, 2.2)
    m.drum("RD_render", 0, 0, 14.4, 15.8, 2.3, TRIM, 8, True, 4.2)
    for a in np.arange(8) * np.pi / 4:    # the gallery's rail
        b = a + np.pi / 4
        for y in (16.3, 16.8):
            m.beam("RD_render", (4.1 * np.sin(a), y, 4.1 * np.cos(a)), (4.1 * np.sin(b), y, 4.1 * np.cos(b)), 0.05, METAL, 3)
        m.beam("RD_render", (4.1 * np.sin(a), 15.8, 4.1 * np.cos(a)), (4.1 * np.sin(a), 16.8, 4.1 * np.cos(a)), 0.06, METAL, 3)
        s, t = np.array((np.sin(a), np.cos(a))), np.array((np.sin(b), np.cos(b)))
        m.quad("RD_render", [(s[0] * 2.9, 15.8, s[1] * 2.9), (t[0] * 2.9, 15.8, t[1] * 2.9), (t[0] * 3.0, 16.7, t[1] * 3.0), (s[0] * 3.0, 16.7, s[1] * 3.0)], TRIM)
        c = [(s[0] * 3.0, 16.7, s[1] * 3.0), (t[0] * 3.0, 16.7, t[1] * 3.0), (t[0] * 3.5, 19.2, t[1] * 3.5), (s[0] * 3.5, 19.2, s[1] * 3.5)]
        m.quad("Glass", c)
        m.beam("RD_render", (s[0] * 3.0, 16.7, s[1] * 3.0), (s[0] * 3.5, 19.2, s[1] * 3.5), 0.14, DARK)
    m.drum("RD_render", 0, 0, 16.0, 17.0, 1.0, DARK, 6)    # the desks inside
    m.drum("RD_render", 0, 0, 19.2, 19.7, 4.0, tint(150, 60, 44), 8)
    m.post("RD_render", 0.5, 0, 19.7, 24.5, 0.1, METAL)
    m.beam("RD_render", (-1.5, 20.6, 0), (1.5, 20.6, 0), 0.35, WHITE)
    m.post("RD_render", -0.0, 0, 19.7, 20.5, 0.3, METAL)
    return m, [(-2.6, 2.6, -2.6, 2.6, -0.3, 16.0), (-2.9, 2.9, 1.4, 3.6, -0.3, 3.0)], (-5, 5, -5, 5)


def tube(m, ribs, colour, sides=8, mat="RD_render"):
    """A fuselage through ribs (v, y, half width, half height)."""
    t = (np.arange(sides) + 0.5) * 2 * np.pi / sides
    for (v0, y0, w0, h0), (v1, y1, w1, h1) in zip(ribs, ribs[1:]):
        for a, b in zip(t, np.roll(t, -1)):
            p = lambda ang, v, y, w, h: (w * np.sin(ang), y + h * np.cos(ang), v)
            m.quad(mat, [p(a, v0, y0, w0, h0), p(b, v0, y0, w0, h0), p(b, v1, y1, w1, h1), p(a, v1, y1, w1, h1)][::-1], colour)


def wing(m, root, tip, thick, colour):
    """A flat tapered wing: root and tip are (u, y, v front, v back)."""
    (u0, y0, f0, b0), (u1, y1, f1, b1) = root, tip
    top = [(u0, y0 + thick, f0), (u1, y1 + thick * 0.4, f1), (u1, y1 + thick * 0.4, b1), (u0, y0 + thick, b0)]
    if u1 < u0:
        top = top[::-1]
    m.quad("RD_render", top, colour)
    m.quad("RD_render", [(p[0], p[1] - (thick if abs(p[0]) == abs(u0) else thick * 0.4) * 1.2, p[2]) for p in top][::-1], [c * 0.8 for c in colour])
    f = [(u0, y0 - thick * 0.2, f0), (u1, y1 - thick * 0.08, f1), (u1, y1 + thick * 0.4, f1), (u0, y0 + thick, f0)]
    m.sheet("RD_render", f if u1 > u0 else f[::-1], colour)


def airliner(burnt=False):
    """A twin-engined airliner, nose toward +v; burnt: broken in three on the ground."""
    ribs = [(-17.0, 4.6, 0.15, 0.2), (-12.5, 4.0, 1.25, 1.35), (-9.0, 3.4, 1.8, 1.8), (10.5, 3.4, 1.8, 1.8), (13.6, 3.2, 1.45, 1.4), (15.4, 2.9, 0.75, 0.7), (16.2, 2.8, 0.08, 0.08)]
    m = Model(ground=False)
    if burnt:
        soot, bare = (0.1, 0.09, 0.085), tint(120, 116, 108)
        with m.at(0, -1.7, -3.0, 0.0):
            tube(m, [(3.0, 3.4, 1.8, 1.8), (6.0, 3.4, 1.8, 1.8)], soot)
            tube(m, ribs[3:], bare)
            tube(m, [(6.0, 3.4, 1.8, 1.8), (10.5, 3.4, 1.8, 1.8)], bare)
            m.picture("dark", 0.0, 4.1, 14.5, 1.3, 0.5)
        with m.at(3.8, -1.7, -2.0, 0.55):
            tube(m, ribs[:3], bare)
            tube(m, [(-9.0, 3.4, 1.8, 1.8), (-6.6, 3.4, 1.8, 1.8)], soot)
            m.beam("RD_render", (0, 4.8, -13.6), (0, 10.0, -16.2), 0.4, bare)
            m.sheet("RD_render", [(0, 5.0, -11.8), (0, 5.0, -15.6), (0, 10.2, -16.8), (0, 10.2, -14.8)][::-1], RED)
            wing(m, (0.3, 4.6, -13.0, -15.6), (4.8, 4.9, -15.0, -16.4), 0.2, bare)
        wing(m, (-3.0, 0.5, 4.0, -1.0), (-16.0, 0.4, 2.0, 0.2), 0.45, soot)
        with m.at(9.0, 0, -1.0, 0.7):
            tube(m, [(-1.8, 0.8, 0.85, 0.85), (1.8, 0.8, 0.95, 0.95)], soot)
        for k, (u, v) in enumerate(((-6, 7), (5, 5), (7, 8), (-3, -8), (10, -10), (1, 13))):
            with m.at(u, 0, v, k * 1.3):
                m.sheet("RD_render", [(-0.9, 0.05, 0.6), (0.9, 0.2, 0.5), (0.7, 0.7, -0.5), (-0.7, 0.35, -0.6)], soot if k % 2 else bare)
        m.quad("RD_render", [(-8, 0.035, 6), (8, 0.035, 5), (9, 0.035, -9), (-6, 0.035, -8)], (0.05, 0.045, 0.04))    # burnt ground
        return m, [(-1.8, 1.8, 0.0, 12.0, -0.3, 3.6), (1.0, 4.2, -14.0, -7.5, -0.3, 3.6)], (-18, 12, -20, 16)
    tube(m, ribs, WHITE)
    for s, face in ((1, "+x"), (-1, "-x")):
        m.box("RD_render", s * 1.68, 3.05, -9.0, s * 1.82, 3.4, 10.5, RED, "+z -z")
        for v in np.arange(-7.5, 10.0, 2.2):
            m.picture("dark", s * 1.78, 3.85, v, 1.5, 0.4, face)
        wing(m, (s * 1.4, 2.6, 4.6, -1.6), (s * 15.0, 3.4, -1.8, -3.6), 0.4, WHITE)
        wing(m, (s * 0.4, 4.4, -13.0, -15.8), (s * 5.2, 4.8, -15.4, -16.8), 0.2, WHITE)
        with m.at(s * 5.6, 0, 3.0):
            tube(m, [(-2.2, 1.9, 0.45, 0.45), (0.8, 1.9, 0.85, 0.85), (2.0, 1.9, 0.8, 0.8), (1.6, 1.9, 0.6, 0.6)], METAL)
        m.box("RD_render", s * 2.5 - 0.14, 0.7, -0.9, s * 2.5 + 0.14, 2.6, -0.6, METAL, "-y +y")
        m.box("RD_render", s * 2.5 - 0.3, 0.0, -1.3, s * 2.5 + 0.3, 0.95, -0.25, DARK, "-y")
    m.box("RD_render", -0.1, 0.5, 10.8, 0.1, 2.0, 11.0, METAL, "-y +y")
    m.box("RD_render", -0.22, 0.0, 10.55, 0.22, 0.7, 11.25, DARK, "-y")
    m.picture("dark", 0.0, 3.95, 14.05, 1.7, 0.45)
    m.sheet("RD_render", [(0, 4.9, -10.4), (0, 4.9, -15.8), (0, 10.6, -17.2), (0, 10.6, -14.9)][::-1], RED)
    m.box("RD_render", 1.7, 0.0, 9.0, 2.7, 0.3, 13.0, METAL, "-y")    # the steps, still at the open door
    m.beam("RD_render", (2.2, 0.2, 12.8), (2.2, 2.4, 9.4), 0.5, METAL)
    m.picture("dark", 1.83, 3.2, 9.4, 0.9, 1.9, "+x")
    return m, [(-1.8, 1.8, -13.0, 13.0, 1.6, 5.2), (-6.4, -4.8, 0.8, 5.0, 1.0, 2.8), (4.8, 6.4, 0.8, 5.0, 1.0, 2.8),
               (-0.25, 0.25, 10.5, 11.3, -0.3, 1.7), (-2.8, -2.2, -1.3, -0.2, -0.3, 1.7), (2.2, 2.8, -1.3, -0.2, -0.3, 1.7)], (-15, 15, -18, 17)


def light_plane():
    m = Model(ground=False)
    tube(m, [(-5.0, 1.5, 0.08, 0.15), (-1.6, 1.35, 0.5, 0.55), (0.4, 1.35, 0.65, 0.7), (2.4, 1.25, 0.6, 0.55), (3.4, 1.2, 0.3, 0.3)], WHITE, 6)
    m.box("RD_render", -0.5, 1.95, -0.6, 0.5, 2.45, 1.2, DARK, "-y")
    m.picture("dark", 0, 2.15, 1.22, 0.95, 0.45)
    for s in (1, -1):
        wing(m, (s * 0.45, 2.4, 1.5, 0.0), (s * 5.4, 2.55, 1.3, 0.2), 0.14, WHITE)
        m.beam("RD_render", (s * 0.6, 1.0, 0.7), (s * 2.8, 2.4, 0.7), 0.06, METAL, 3)
        wing(m, (s * 0.1, 1.5, -4.0, -5.0), (s * 1.6, 1.5, -4.4, -5.1), 0.08, BLUE)
        m.beam("RD_render", (s * 0.4, 1.0, 0.4), (s * 1.0, 0.3, 0.3), 0.08, METAL, 3)
        m.box("RD_render", s * 1.0 - 0.09, 0.0, 0.05, s * 1.0 + 0.09, 0.5, 0.55, DARK, "-y")
    m.box("RD_render", -0.08, 0.0, 2.6, 0.08, 0.45, 3.0, DARK, "-y")
    m.beam("RD_render", (0, 0.4, 2.8), (0, 1.0, 2.8), 0.06, METAL, 3)
    m.sheet("RD_render", [(0, 1.5, -3.7), (0, 1.5, -5.0), (0, 2.9, -5.2), (0, 2.9, -4.6)][::-1], BLUE)
    m.beam("RD_render", (-0.7, 0.6, 3.45), (0.7, 1.85, 3.45), 0.08, DARK)
    return m, [(-0.65, 0.65, -3.5, 3.5, 0.6, 2.0)], (-6, 6, -5.5, 4)


def terminal():
    """The airport's terminal: a long glazed front under a deep roof."""
    front = [(u, 3.0, 0.4, 2.6, k) for u, k in ((-13.6, "boards"), (-10.0, "shop"), (-6.4, "shop"), (-3.2, "dark"), (3.2, "shop"), (6.4, "boards"), (10.0, "shop"), (13.6, "dark"))]
    front = [(u, 2.4 if abs(u) == 3.2 else w, s, h, k) for u, w, s, h, k in front]
    m, solid, route, top = model(2, 16.0, 8.0, door=(-1.5, 1.5), door_top=2.6, colour=tint(178, 178, 168), trim=tint(96, 104, 108), base=tint(62, 72, 80),
                                 window=(2.4, 0.7, 2.4), spacing=3.4, margin=2.2, seed=61, front=front, boarded=0.1, broken=0.3)
    m.box("RD_render", -16.6, top + 0.14, -8.4, 16.6, top + 0.5, 10.4, tint(110, 116, 116))    # the roof flies out over the drive
    for u in (-15.0, -7.5, 7.5, 15.0):
        m.beam("RD_render", (u, 0.0, 9.6), (u, top + 0.2, 9.9), 0.3, METAL)
    m.picture("terminal", 0.0, 3.35, 8.12, 11.0, 0.8)
    m.picture("poster_evac", 2.1, 1.5, 8.09, 0.7, 0.95)
    m.picture("tag_help", -10.0, 5.0, 8.04, 6.0, 1.5)
    solid += [(u - 0.2, u + 0.2, 9.4, 10.1, -0.3, 6.5) for u in (-15.0, -7.5, 7.5, 15.0)]
    return m, solid, route


def prison_block():
    """The cell house: three storeys of barred slots, an entrance block, a yard gate sign."""
    m, solid, route, top = model(3, 15.0, 6.5, door=(-0.9, 0.9), door_top=2.4, colour=tint(132, 130, 122), trim=tint(98, 96, 90), base=tint(66, 64, 60),
                                 window=(0.8, 1.35, 2.25), spacing=2.1, margin=1.4, seed=71, boarded=0.05, broken=0.45, parapet=0.9, furnished=False)
    for s in (-1, 1):    # stair towers at the corners
        m.box("RD_render", s * 15.05, 0.0, 6.5, s * 12.6, top + 1.6, 7.4, tint(120, 118, 110), "-y -z")
        m.picture("dark", s * 13.8, 6.0, 7.42, 0.7, 5.0)
    m.box("RD_render", -2.4, 2.9, 6.5, 2.4, 3.25, 8.4, tint(98, 96, 90), "-z")
    m.picture("prison", 0.0, 3.9, 6.58, 6.0, 0.9)
    m.picture("tag_dead", 5.6, 1.1, 6.57, 4.6, 1.15)
    posts = [(-2.2, 0, 8.0, -1.9, 2.9, 8.3), (1.9, 0, 8.0, 2.2, 2.9, 8.3)]
    m.boxes("RD_render", posts, METAL, "-y +y")
    for u in np.arange(-12.0, 12.1, 4.8):
        m.both("wire", u, top + 0.5, 6.4, 4.8, 0.8)
    return m, solid + [stop(p, -0.3) for p in posts] + [(-15.05, -12.6, 6.5, 7.4, -0.3, 10), (12.6, 15.05, 6.5, 7.4, -0.3, 10)], route


def prison_tower():
    """What stands on each corner tower of the prison wall (origin at the tower's top): a cabin with a
    walkway, searchlight, siren and sandbags, and the guard's things as he left them."""
    m, paint = Model(ground=False), tint(104, 106, 98)
    m.box("RD_render", -3.4, 0.0, -3.4, 3.4, 0.3, 3.4, CONCRETE)
    for s in (-1, 1):    # brackets under the walkway
        for t in (-2.2, 0.0, 2.2):
            m.beam("RD_render", (s * 3.3, 0.0, t), (s * 3.0, -0.7, t), 0.16, DARK, 3)
            m.beam("RD_render", (t, 0.0, s * 3.3), (t, -0.7, s * 3.0), 0.16, DARK, 3)
    for a in (-2.6, 2.6):
        for b in (-2.6, 2.6):
            m.post("RD_render", a, b, 0.3, 3.0, 0.25, DARK)
    for s in (-2.6, 2.6):
        m.box("RD_render", -2.6, 0.3, s - 0.08, 2.6, 1.3, s + 0.08, paint)
        m.box("RD_render", s - 0.08, 0.3, -2.6, s + 0.08, 1.3, 2.6, paint)
        for t in (-0.9, 0.9):    # mullions, and the lintel over the lost glass
            m.post("RD_render", t, s, 1.3, 2.7, 0.08, DARK)
            m.post("RD_render", s, t, 1.3, 2.7, 0.08, DARK)
        m.box("RD_render", -2.6, 2.7, s - 0.06, 2.6, 3.0, s + 0.06, paint, "+y")
        m.box("RD_render", s - 0.06, 2.7, -2.6, s + 0.06, 3.0, 2.6, paint, "+y")
        k = 1 if s > 0 else -1
        for y in (0.75, 1.2):    # the walkway's rail
            m.beam("RD_render", (-3.35, y, k * 3.35), (3.35, y, k * 3.35), 0.05, METAL, 3)
            m.beam("RD_render", (k * 3.35, y, -3.35), (k * 3.35, y, 3.35), 0.05, METAL, 3)
        for t in (-3.35, 0.0):
            m.post("RD_render", k * t, k * 3.35, 0.3, 1.2, 0.05, METAL)
            m.post("RD_render", k * 3.35, k * t, 0.3, 1.2, 0.05, METAL)
    m.drum("RD_sheet", 0, 0, 3.0, 4.3, 4.6, tint(90, 70, 58), 4, False, 0.3)
    m.sheet("RD_render", [(-3.2, 3.0, 3.2), (3.2, 3.0, 3.2), (3.2, 3.0, -3.2), (-3.2, 3.0, -3.2)], DARK)
    m.beam("RD_render", (0, 4.2, 0), (0, 6.4, 0), 0.06, DARK, 3)
    for a, b in ((-0.45, -0.2), (0.2, 0.45)):    # siren horns
        m.beam("RD_render", (a, 4.75, 0), (b, 4.75, 0), 0.3, YELLOW, 6, True)
    for s in (-1, 1):    # searchlights on two opposite corners, so each tower lights both ways
        m.post("RD_render", s * 3.0, s * 3.0, 0.3, 1.5, 0.1, METAL)
        m.beam("RD_render", (s * 2.9, 1.75, s * 2.9), (s * 3.3, 1.6, s * 3.3), 0.6, METAL, 8, True)
        m.beam("RD_render", (s * 3.3, 1.6, s * 3.3), (s * 3.33, 1.59, s * 3.33), 0.48, (1.3, 1.25, 1.1), 8, True)
        for k in range(5):    # sandbags on the sill
            m.box("RD_render", -2.2 + 0.62 * k, 1.3, s * 2.6 - 0.2, -1.62 + 0.62 * k, 1.52, s * 2.6 + 0.2, [c * (0.85 + 0.08 * (k % 3)) for c in SAND], "-y")
        for t in (-0.22, 0.22):    # a ladder down the outside, two sides, stopping above a man's reach
            m.beam("RD_render", (s * 3.12, -6.0, t), (s * 3.12, 1.2, t), 0.06, METAL, 3)
        for y in np.arange(-5.8, 0.2, 0.45):
            m.beam("RD_render", (s * 3.12, y, -0.22), (s * 3.12, y, 0.22), 0.04, METAL, 3)
    m.box("RD_render", -0.6, 0.3, -0.4, 0.5, 1.1, 0.3, TIMBER, "-y")    # a chest with the radio on it
    m.box("RD_render", -0.35, 1.1, -0.2, 0.15, 1.4, 0.1, OLIVE, "-y")
    return m, [], (-3, 3, -3, 3)


MAKERS = {"Lm_containers": containers, "Lm_crane": crane, "Lm_boat": boat, "Lm_dock": dock, "Lm_quarry": quarry_plant,
          "Lm_tower": comm_tower, "Lm_lumber": lumber_yard, "Lm_outpost": outpost, "Lm_pier": pier, "Lm_sts": sts_crane,
          "Lm_ship": ship, "Lm_warehouse": warehouse, "Lm_hangar": hangar, "Lm_atc": control_tower, "Lm_plane": airliner,
          "Lm_plane_wreck": lambda: airliner(True), "Lm_plane_small": light_plane, "Lm_prison_tower": prison_tower}
