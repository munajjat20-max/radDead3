"""Props of the towns and the story scenes: vehicles, barriers, shopfronts, house extras, street
furniture and town landmarks. A maker adds its thing to a `Model` at the origin (front +v) and
returns its colliders as (u0, u1, v0, v1, base, top).
"""
import numpy as np

from world_kit import DARK, METAL, Model, tint
from world_landmarks import BLUE, CONCRETE, GREEN, OLIVE, RED, RUST, SAND, TIMBER, WHITE, YELLOW

GLASS, RUBBER, SOOT, CREAM = (0.05, 0.07, 0.085), (0.04, 0.04, 0.042), (0.09, 0.085, 0.08), tint(178, 170, 146)


# --- vehicles ---------------------------------------------------------------------------------

def wheels(m, half, spots, r=0.42, width=0.28, flat=()):
    for k, v in enumerate(spots):
        for s in (-1, 1):
            y = r * (0.55 if (k, s) in flat else 1.0)
            m.beam("RD_render", (s * (half - width), y, v), (s * half, y, v), 2 * r, RUBBER, 8, True)
            m.beam("RD_render", (s * half, y, v), (s * (half + 0.02), y, v), r, METAL, 6, True)


def profile(m, half, points, colour, low):
    """A car body from its side outline: (v, y, kind) from the tail over the roof to the nose, where
    kind is what covers the strip up to the next point ("body" or "glass")."""
    for (v0, y0, kind), (v1, y1, _) in zip(points, points[1:]):
        c = GLASS if kind == "glass" else colour
        m.quad("RD_render", [(half, y0, v0), (-half, y0, v0), (-half, y1, v1), (half, y1, v1)], c)
        if v1 - v0 > 0.01:
            for s in (1, -1):
                p = [(s * half, low, v1), (s * half, low, v0), (s * half, y0, v0), (s * half, y1, v1)]
                m.quad("RD_render", p if s > 0 else [p[1], p[0], p[3], p[2]], colour)


def sedan(m, colour, burnt=False, doors=None):
    """A four-door car, 4.5 m; `doors` stand open."""
    c = SOOT if burnt else colour
    profile(m, 0.86, [(-2.2, 0.35, "body"), (-2.2, 0.85, "body"), (-1.55, 0.92, "glass"), (-1.0, 1.42, "body"), (0.45, 1.42, "glass"),
                      (1.1, 0.95, "body"), (2.15, 0.78, "body"), (2.25, 0.35, "body")], c, 0.3)
    for s, face in ((1, "+x"), (-1, "-x")):
        for v, w in ((-0.65, 0.7), (0.15, 0.75)):
            m.picture("dark", s * 0.87, 1.17, v, w, 0.34, face)
        if doors:
            m.sheet("RD_render", [(s * 0.88, 0.4, 0.7), (s * 1.5, 0.4, 0.3), (s * 1.5, 1.0, 0.3), (s * 0.88, 1.0, 0.7)][:: s], c)
    wheels(m, 0.88, (-1.4, 1.35), 0.33, 0.22, flat={(0, 1), (1, -1)} if burnt else ())
    if not burnt:
        for s in (-1, 1):
            m.box("RD_render", s * 0.62 - 0.16, 0.6, 2.18, s * 0.62 + 0.16, 0.74, 2.25, (1.2, 1.2, 1.1), "-z")
            m.box("RD_render", s * 0.62 - 0.16, 0.66, -2.24, s * 0.62 + 0.16, 0.8, -2.18, tint(150, 24, 20), "+z")
    return [(-0.88, 0.88, -2.2, 2.25, -0.3, 1.0), (-0.8, 0.8, -1.4, 0.9, 1.0, 1.42)]


def police_car(m):
    out = sedan(m, WHITE, doors=True)
    for s, face in ((1, "+x"), (-1, "-x")):
        m.picture("police", s * 0.88, 0.72, -0.25, 1.9, 0.26, face)
    m.box("RD_render", -0.6, 1.42, -0.45, -0.05, 1.56, -0.2, tint(40, 80, 180), "-y")
    m.box("RD_render", 0.05, 1.42, -0.45, 0.6, 1.56, -0.2, tint(180, 34, 30), "-y")
    return out


def ambulance(m, colour=WHITE, stripe=RED):
    """A box ambulance, 5.8 m, its back doors open at -v."""
    m.box("RD_render", -1.05, 0.5, -2.9, 1.05, 2.65, 0.9, colour, "-z -y")
    m.box("RD_render", -1.0, 0.55, -2.88, 1.0, 2.6, -0.2, (0.2, 0.2, 0.19), "-z +x -x +y -y +z")
    for c in ([(-1.0, 0.55, -0.4), (1.0, 0.55, -0.4), (1.0, 2.6, -0.4), (-1.0, 2.6, -0.4)][::-1],
              [(-1.0, 0.56, -2.9), (-1.0, 0.56, -0.4), (1.0, 0.56, -0.4), (1.0, 0.56, -2.9)],
              [(-1.0, 0.55, -2.9), (-1.0, 0.55, -0.4), (-1.0, 2.6, -0.4), (-1.0, 2.6, -2.9)][::-1],
              [(1.0, 0.55, -2.9), (1.0, 0.55, -0.4), (1.0, 2.6, -0.4), (1.0, 2.6, -2.9)]):
        m.quad("RD_render", c, (0.3, 0.3, 0.28))
    for s in (-1, 1):
        m.sheet("RD_render", [(s * 1.05, 0.55, -2.9), (s * 1.9, 0.55, -3.4), (s * 1.9, 2.6, -3.4), (s * 1.05, 2.6, -2.9)][:: s], colour)
    with m.at(0, 0, 0.9):
        profile(m, 0.98, [(0.0, 2.0, "body"), (0.5, 2.0, "glass"), (1.15, 1.25, "body"), (1.95, 1.05, "body"), (2.0, 0.45, "body")], colour, 0.45)
    for s, face in ((1, "+x"), (-1, "-x")):
        m.box("RD_render", s * 1.05, 1.0, -2.9, s * 1.07, 1.25, 0.9, stripe, "-z +z")
        m.picture("cross_red", s * 1.075, 1.9, -1.2, 0.8, 0.8, face)
        m.picture("dark", s * 0.99, 1.6, 1.25, 0.6, 0.55, face)
    m.box("RD_render", -0.8, 2.65, 0.4, 0.8, 2.82, 0.75, tint(40, 80, 180), "-y")
    m.picture("emergency", 0.0, 2.35, 0.91, 1.7, 0.24)
    wheels(m, 1.05, (-1.9, 1.9), 0.38)
    return [(-1.05, 1.05, -2.9, 2.9, -0.3, 2.0), (-1.05, 1.05, -2.9, 0.9, 2.0, 2.65)]


def army_truck(m, colour=OLIVE, canvas=True):
    """A 7 m cargo truck."""
    m.box("RD_render", -1.2, 0.75, -3.5, 1.2, 1.0, 1.4, DARK)
    for s in (-1, 1):
        m.box("RD_render", s * 1.2, 1.0, -3.5, s * 1.12, 1.6, 1.2, colour, "-y")
    m.box("RD_render", -1.2, 1.0, 1.1, 1.2, 1.7, 1.2, colour, "-y")
    if canvas:
        for s in (1, -1):
            for c in ([(s * 1.22, 1.5, 1.2), (s * 1.22, 1.5, -3.5), (s * 1.22, 2.7, -3.5), (s * 1.22, 2.7, 1.2)],
                      [(s * 1.22, 2.7, 1.2), (s * 1.22, 2.7, -3.5), (0, 3.05, -3.5), (0, 3.05, 1.2)]):
                m.sheet("RD_render", c if s > 0 else [c[1], c[0], c[3], c[2]], [k * 1.15 for k in colour])
        m.sheet("RD_render", [(-1.2, 1.5, 1.21), (1.2, 1.5, 1.21), (1.2, 2.7, 1.21), (-1.2, 2.7, 1.21)], colour)
    m.box("RD_render", -1.15, 0.8, 1.5, 1.15, 2.4, 2.7, colour)
    m.box("RD_render", -0.95, 0.8, 2.7, 0.95, 1.55, 3.6, colour, "-z")
    m.picture("dark", 0.0, 1.98, 2.71, 1.9, 0.6)
    for s, face in ((1, "+x"), (-1, "-x")):
        m.picture("dark", s * 1.16, 1.95, 2.1, 0.8, 0.6, face)
        m.picture("star", s * 1.16, 1.25, 2.1, 0.45, 0.45, face)
        m.box("RD_render", s * 0.95, 0.75, 2.75, s * 1.25, 1.05, 3.55, colour)
    m.box("RD_render", -1.2, 0.55, 3.6, 1.2, 0.85, 3.75, DARK)
    wheels(m, 1.2, (-2.7, -1.6, 3.05), 0.52, 0.34)
    return [(-1.22, 1.22, -3.5, 3.7, -0.3, 1.7), (-1.22, 1.22, -3.5, 2.7, 1.7, 2.7 if canvas else 1.75)]


def bus(m, colour=tint(150, 142, 118), stripe=GREEN, burnt=False):
    """A 10 m town bus, its front door open on +u."""
    c = SOOT if burnt else colour
    m.box("RD_render", -1.25, 0.45, -5.0, 1.25, 1.55, 5.0, c, "-y")
    m.box("RD_render", -1.25, 2.45, -5.0, 1.25, 2.95, 5.0, c, "-y")
    m.box("RD_render", -1.2, 1.55, -4.95, 1.2, 2.45, 4.95, GLASS, "-y +y")
    m.box("RD_render", -0.9, 2.95, -3.0, 0.9, 3.12, 1.0, [k * 0.8 for k in c], "-y")
    for s in (1, -1):
        for v in np.arange(-4.94, 5.0, 1.64):
            m.box("RD_render", s * 1.2, 1.55, v - 0.06, s * 1.25, 2.45, v + 0.06, c, "-y +y")
        if not burnt:
            m.box("RD_render", s * 1.25, 0.95, -5.0, s * 1.27, 1.2, 5.0, stripe, "-z +z")
    m.box("RD_render", 1.22, 0.4, 3.4, 1.27, 2.5, 4.5, (0.03, 0.03, 0.03), "-x")
    if not burnt:
        m.picture("evac", 0.0, 2.7, 5.01, 2.2, 0.3)
        m.picture("tag_help", 1.28, 1.35, -1.6, 4.0, 0.9, "+x")
        for u in (-0.9, 0.9):
            m.box("RD_render", u - 0.18, 0.7, 5.0, u + 0.18, 0.95, 5.04, (1.2, 1.2, 1.1), "-z")
    wheels(m, 1.25, (-3.2, 3.0), 0.48, 0.3, flat={(0, 1)} if burnt else ())
    return [(-1.25, 1.25, -5.0, 5.0, -0.3, 2.95)]


def fire_engine(m):
    m.box("RD_render", -1.2, 0.55, -3.7, 1.2, 2.75, 1.3, RED, "-y")
    m.box("RD_render", -1.2, 0.55, 1.45, 1.2, 2.65, 3.7, RED, "-y")
    m.box("RD_render", -1.1, 0.55, 1.3, 1.1, 2.4, 1.45, DARK, "+z -z -y")
    m.box("RD_render", -1.25, 0.95, -3.72, 1.25, 1.15, 3.72, WHITE, "-y")
    m.picture("dark", 0.0, 2.05, 3.71, 2.1, 0.8)
    m.picture("fire", 0.0, 1.38, 3.72, 2.0, 0.24)
    for s, face in ((1, "+x"), (-1, "-x")):
        for v in (1.95, 3.1):
            m.picture("dark", s * 1.21, 2.0, v, 0.85, 0.7, face)
        for v in (-2.95, -1.55, -0.15):
            m.picture("shutter", s * 1.21, 1.95, v, 1.3, 1.3, face)
    for u in (-0.35, 0.35):    # the ladder on the roof
        m.beam("RD_render", (u, 3.05, -3.9), (u, 3.05, 2.8), 0.08, METAL)
    for v in np.arange(-3.7, 2.8, 0.5):
        m.beam("RD_render", (-0.35, 3.05, v), (0.35, 3.05, v), 0.05, METAL, 3)
    for v in (-2.6, 0.8):
        m.box("RD_render", -0.5, 2.75, v - 0.06, 0.5, 3.0, v + 0.06, METAL, "-y")
    m.box("RD_render", -1.0, 2.65, 3.0, 1.0, 2.83, 3.3, tint(40, 80, 180), "-y")
    m.box("RD_render", -1.25, 0.4, 3.7, 1.25, 0.75, 3.95, METAL)
    wheels(m, 1.22, (-2.2, 2.55), 0.52, 0.34)
    return [(-1.25, 1.25, -3.75, 3.95, -0.3, 2.75)]


# --- barriers and small things ----------------------------------------------------------------

def jersey(m, u, v, yaw=0.0, colour=CONCRETE):
    """A 2 m concrete barrier with its splayed foot."""
    with m.at(u, 0, v, yaw):
        for y0, y1, w0, w1 in ((0.0, 0.28, 0.32, 0.26), (0.28, 0.9, 0.26, 0.1)):
            for s in (1, -1):
                p = [(-1.0, y0, w0), (1.0, y0, w0), (1.0, y1, w1), (-1.0, y1, w1)]
                m.quad("RD_render", p if s > 0 else [(-a, b, -c) for a, b, c in p], colour)
            for s in (1, -1):
                p = [(1.0, y0, w0), (1.0, y0, -w0), (1.0, y1, -w1), (1.0, y1, w1)]
                m.quad("RD_render", p if s > 0 else [(-a, b, -c) for a, b, c in p], colour)
        m.quad("RD_render", [(-1.0, 0.9, 0.1), (1.0, 0.9, 0.1), (1.0, 0.9, -0.1), (-1.0, 0.9, -0.1)], colour)


def bag(m, u, v, yaw, colour=(0.05, 0.052, 0.055), high=0.32):
    """A filled body bag, or a sheeted body."""
    with m.at(u, 0, v, yaw):
        for v0, v1, w0, w1, h0, h1 in ((-0.95, -0.6, 0.12, 0.24, 0.12, 0.26), (-0.6, 0.35, 0.24, 0.3, 0.26, high), (0.35, 0.95, 0.3, 0.12, high, 0.14)):
            m.quad("RD_render", [(-w0, h0, v0), (-w1, h1, v1), (w1, h1, v1), (w0, h0, v0)], colour)
            for s in (1, -1):
                p = [(s * (w1 + 0.08), 0.01, v1), (s * (w0 + 0.08), 0.01, v0), (s * w0, h0, v0), (s * w1, h1, v1)]
                m.quad("RD_render", p if s > 0 else [p[1], p[0], p[3], p[2]], [c * 0.8 for c in colour])


def board(m, name, u, v, w=2.4, h=0.3, y=1.7, yaw=0.0):
    """A sign on two posts."""
    with m.at(u, 0, v, yaw):
        for s in (-1, 1):
            m.post("RD_render", s * w * 0.42, -0.05, 0.0, y + h / 2, 0.08, TIMBER)
        m.box("RD_render", -w / 2, y - h / 2, -0.03, w / 2, y + h / 2, 0.0, DARK, "+z")
        m.picture(name, 0.0, y, 0.005, w, h)


def floodlight(m, u, v, yaw=0.0):
    with m.at(u, 0, v, yaw):
        for a in (0.0, 2.09, 4.19):
            m.beam("RD_render", (0, 1.1, 0), (0.7 * np.sin(a), 0, 0.7 * np.cos(a)), 0.05, METAL, 3)
        m.post("RD_render", 0, 0, 1.0, 2.9, 0.07, METAL)
        for s in (-0.35, 0.35):
            m.box("RD_render", s - 0.28, 2.75, -0.08, s + 0.28, 3.15, 0.1, YELLOW)
            m.box("RD_render", s - 0.23, 2.8, 0.1, s + 0.23, 3.1, 0.12, (1.3, 1.3, 1.2), "-z")


def trestle(m, u, v, yaw=0.0):
    """A striped wooden road barrier."""
    with m.at(u, 0, v, yaw):
        for s in (-0.9, 0.9):
            m.beam("RD_render", (s, 0, -0.35), (s, 1.0, 0.0), 0.07, TIMBER)
            m.beam("RD_render", (s, 0, 0.35), (s, 1.0, 0.0), 0.07, TIMBER)
        m.both("hazard", 0.0, 0.85, 0.0, 2.4, 0.28)


def drums(m, spots, colours=(RUST, BLUE, GREEN)):
    for k, (u, v) in enumerate(spots):
        m.drum("RD_render", u, v, 0.0, 0.9, 0.3, colours[k % len(colours)], 8)


def planks_wall(m, a, b, high=1.7, seed=0, colour=TIMBER):
    """A rough wall of upright boards from `a` to `b`, no two alike."""
    rng = np.random.default_rng(seed)
    a, b = np.array(a, float), np.array(b, float)
    d = (b - a) / np.linalg.norm(b - a)
    n = np.array((-d[1], d[0]))
    for s in np.arange(0.0, np.linalg.norm(b - a) - 0.05, 0.3):
        if rng.random() < 0.05:
            continue
        p, q, h = a + d * s, a + d * (s + 0.27), high + rng.uniform(-0.25, 0.25)
        t = rng.uniform(0.7, 1.15)
        m.sheet("RD_render", [(p[0], 0, p[1]), (q[0], 0, q[1]), (q[0], h + rng.uniform(-0.1, 0.1), q[1]), (p[0], h, p[1])], [c * t for c in colour])
    for y in (0.45, high - 0.45):
        for side in (0.05, -0.05):
            p, q = a + n * side, b + n * side
            m.beam("RD_render", (p[0], y, p[1]), (q[0], y, q[1]), 0.07, [c * 0.7 for c in colour], 3)


# --- shopfronts and house extras (hung on the front of a building at v = 0) -------------------

SHOPS = {"grocer": GREEN, "pharmacy": tint(60, 110, 86), "cafe": BLUE, "hardware": tint(104, 62, 46), "butcher": RED, "books": tint(74, 62, 84),
         "laundry": tint(78, 112, 122), "bar": tint(48, 46, 50), "tailor": tint(84, 76, 64), "motel": tint(86, 66, 58), "market": tint(140, 82, 52), "bank": tint(70, 82, 76)}


def shopfront(m, name, width=8.4, y=2.65, high=0.62, drop=0.42):
    """A fascia with the shop's name, a striped awning on arms, a hanging sign."""
    colour = SHOPS[name]
    h = width / 2
    m.box("RD_render", -h, y, 0.0, h, y + high, 0.16, colour, "-z")
    m.picture(name, 0.0, y + high / 2, 0.17, 5.2, high - 0.06)
    pale = tint(176, 170, 150)
    for k, u in enumerate(np.arange(-h + 0.2, h - 0.5, 0.8)):    # sags toward one end
        s = 0.04 * np.sin(k * 0.9)
        m.sheet("RD_render", [(u, y - drop + s, 1.25), (u + 0.8, y - drop + s, 1.25), (u + 0.8, y, 0.12), (u, y, 0.12)], pale if k % 2 else colour)
    for u in (-h + 0.25, h - 0.45):
        m.beam("RD_render", (u, y - 0.6, 0.05), (u, y - drop, 1.2), 0.05, DARK, 3)
    m.beam("RD_render", (h - 0.1, y + 1.2, 0.0), (h - 0.1, y + 1.2, 1.1), 0.05, DARK, 3)
    m.both(name, h - 0.1, y + 0.95, 0.62, 0.95, 0.4, "z")


def house_extra(m, kind, u0, u1, roof):
    """Small things on a house front that tell it from the next: a porch, a dish, a tarpaulin, boards."""
    mid = (u0 + u1) / 2
    if kind == "porch":
        for u in (u0 + 0.4, mid, u1 - 0.4):
            m.post("RD_render", u, 1.5, 0.0, 2.3, 0.12, TIMBER)
        m.sheet("RD_sheet", [(u0 + 0.1, 2.2, 1.8), (u1 - 0.1, 2.2, 1.8), (u1 - 0.1, 2.65, 0.0), (u0 + 0.1, 2.65, 0.0)], RUST)
    elif kind == "dish":
        m.box("RD_render", u1 - 1.6, 1.9, 0.0, u1 - 0.8, 2.45, 0.38, METAL, "-z")
        m.picture("vent", u1 - 1.2, 2.17, 0.39, 0.5, 0.5)
        m.beam("RD_render", (u0 + 0.6, roof - 0.5, 0.0), (u0 + 0.6, roof + 0.4, 0.3), 0.05, DARK, 3)
        ring = [(0.36 * np.cos(t), 0.36 * np.sin(t)) for t in np.arange(8) * np.pi / 4]
        for k in range(0, 6, 2):
            m.sheet("RD_render", [(u0 + 0.6 + a, roof + 0.45 + b, 0.4 + 0.2 * b) for a, b in (ring[0], ring[k + 1], ring[k + 2], ring[k + 3])], WHITE)
    elif kind == "boards":
        m.picture("boards_x", mid + 1.8, 1.25, 0.12, 1.7, 1.5)
        m.picture("tag_dead", mid - 2.4, 1.35, 0.1, 2.6, 0.65)
        m.picture("hand", mid - 0.95, 1.3, 0.1, 0.24, 0.32)
    elif kind == "store":    # wood, a bin, a chair: somebody lived on this step
        for k in range(9):
            m.beam("RD_render", (u0 + 0.7, 0.14 + 0.24 * (k // 4), 0.25 + 0.25 * (k % 4)), (u0 + 2.0, 0.14 + 0.24 * (k // 4), 0.25 + 0.25 * (k % 4)), 0.22, TIMBER, 6)
        m.drum("RD_render", u1 - 0.8, 0.5, 0.0, 0.95, 0.3, METAL, 8)
        m.beam("RD_render", (u0 + 0.3, roof - 0.3, 0.7), (u1 - 0.3, roof - 0.45, 0.7), 0.03, DARK, 3)
        for k, c in enumerate((RED, WHITE, BLUE)):
            u = mid + 0.9 * (k - 1)
            m.sheet("RD_render", [(u - 0.3, roof - 1.15, 0.72), (u + 0.3, roof - 1.1, 0.72), (u + 0.3, roof - 0.4, 0.7), (u - 0.3, roof - 0.4, 0.7)], c)


def alley(m, kind, width):
    """What fills the gap beside a house, `width` wide, leaving 1.4 m to slip through on +u."""
    end = width - 1.4
    a = -width / 2
    if kind == 0:
        planks_wall(m, (a, 0.0), (a + end, 0.0), 1.8, 3)
        m.picture("tag_out", a + end / 2, 1.0, 0.04, min(2.0, end), 0.5)
    elif kind == 1:
        m.both("fence", a + end / 2, 0.95, 0.0, end, 1.9)
        m.post("RD_render", a + end, 0.0, 0.0, 2.0, 0.08, METAL)
        m.sheet("RD_render", [(a + 0.2, 0.0, -0.9), (a + 1.3, 0.0, -0.5), (a + 1.2, 1.4, -0.12), (a + 0.3, 1.4, -0.12)], TIMBER)
    else:
        m.box("RD_brick", a, 0.0, -0.12, a + end, 1.5, 0.12, (0.85, 0.8, 0.75), "-y")
        m.box("RD_render", a - 0.02, 1.5, -0.17, a + end + 0.05, 1.6, 0.17, CONCRETE, "-y")
        m.picture("poster_missing", a + end * 0.5, 0.95, 0.13, 0.45, 0.6)
    return [(a, a + end, -0.12, 0.12, -0.3, 1.6)]


def back_yard(m, kind):
    """Behind a house (its back wall at v = 0): a fence 6.5 m out, half fallen, and what stood in the yard."""
    solids = []
    def fence(a, b, style):
        if style == "wood":
            planks_wall(m, a, b, 1.6, kind)
        elif style == "wire":
            m.both("fence", (a[0] + b[0]) / 2, 0.85, a[1], b[0] - a[0], 1.7)
        else:
            m.box("RD_brick", a[0], 0.0, a[1] - 0.1, b[0], 1.35, b[1] + 0.1, (0.8, 0.76, 0.72), "-y")
        solids.append((a[0], b[0], a[1] - 0.1, b[1] + 0.1, -0.3, 1.5))
    style = ("wood", "wire", "brick", "wood")[kind]
    fence((-4.4, -6.5), (-1.4, -6.5), style)
    fence((0.6, -6.5), (4.4, -6.5), style)
    if kind == 0:    # a shed and its padlock broken
        m.box("RD_render", 2.0, 0.0, -5.9, 4.2, 2.0, -4.0, TIMBER, "-y")
        m.sheet("RD_sheet", [(1.8, 2.0, -3.7), (4.4, 2.0, -3.7), (4.4, 2.14, -6.1), (1.8, 2.14, -6.1)], RUST)
        m.picture("dark", 3.0, 0.95, -3.98, 0.9, 1.8)
        solids.append((2.0, 4.2, -5.9, -4.0, -0.3, 2.0))
    elif kind == 1:    # a vegetable bed gone wild, a water butt
        for k in range(3):
            m.box("RD_render", -3.8, 0.0, -5.8 + k * 1.2, 0.2, 0.16, -5.1 + k * 1.2, tint(62, 48, 36), "-y")
            for u in np.arange(-3.4, 0.1, 0.8):
                m.beam("RD_render", (u, 0.1, -5.45 + k * 1.2), (u + 0.1, 0.9, -5.45 + k * 1.2), 0.04, TIMBER, 3)
        drums(m, ((3.9, -1.2), (3.2, -1.1)), (BLUE, RUST))
    elif kind == 2:    # washing still on the line
        for u in (-3.6, 3.2):
            m.post("RD_render", u, -3.6, 0.0, 2.2, 0.09, TIMBER)
        m.beam("RD_render", (-3.6, 2.1, -3.6), (3.2, 2.1, -3.6), 0.02, DARK, 3)
        for k, (u, w, h) in enumerate(((-2.8, 0.7, 1.1), (-1.6, 1.4, 1.5), (0.6, 0.6, 0.9), (1.7, 0.8, 1.2))):
            m.sheet("RD_render", [(u, 2.05 - h, -3.5), (u + w, 2.12 - h, -3.55), (u + w, 2.08, -3.6), (u, 2.08, -3.6)], (WHITE, SAND, RED, BLUE)[k])
    else:    # a swing set, one seat hanging
        for u in (-2.8, 0.2):
            for d in (-0.8, 0.8):
                m.beam("RD_render", (u, 0, -3.6 + d), (u, 2.1, -3.6), 0.08, RED)
        m.beam("RD_render", (-2.8, 2.1, -3.6), (0.2, 2.1, -3.6), 0.08, RED)
        for u, low in ((-2.2, 0.5), (-1.7, 0.5), (-0.8, 0.5), (-0.5, 0.05)):
            m.beam("RD_render", (u, low, -3.6), (u if low > 0.1 else -0.8, 2.1, -3.6), 0.02, DARK, 3)
        m.box("RD_render", -2.25, 0.46, -3.75, -1.65, 0.5, -3.45, TIMBER)
        m.box("RD_render", 2.6, 0.0, -5.4, 4.1, 0.5, -3.9, SAND, "-y")
        solids.append((2.6, 4.1, -5.4, -3.9, -0.3, 0.5))
    return solids


# --- street furniture -------------------------------------------------------------------------

def phone_box(m):
    for u in (-0.45, 0.45):
        for v in (-0.45, 0.45):
            m.post("RD_render", u, v, 0.0, 2.3, 0.1, RED)
    m.box("RD_render", -0.52, 2.2, -0.52, 0.52, 2.5, 0.52, RED)
    m.box("RD_render", -0.45, 0.0, -0.47, 0.45, 2.2, -0.42, RED, "-y +y")
    for s, face in ((0.45, "+x"), (-0.45, "-x")):
        m.picture("dark", s, 1.1, 0.0, 0.8, 2.2, face)
    m.box("RD_render", -0.18, 1.0, -0.42, 0.18, 1.6, -0.25, DARK, "-z")
    return [(-0.5, 0.5, -0.5, 0.5, -0.3, 2.4)]


def signals(m):
    """Traffic lights on an arm over the road, dead."""
    m.post("RD_render", 0, 0, 0.0, 5.4, 0.16, DARK)
    m.beam("RD_render", (0, 5.2, 0), (0, 5.5, 3.6), 0.12, DARK)
    for y, v in ((2.6, 0.0), (4.6, 3.5)):
        m.box("RD_render", -0.16, y, v - 0.18, 0.16, y + 0.95, v + 0.18, (0.06, 0.06, 0.06))
        for k, c in enumerate((tint(40, 70, 44), tint(110, 84, 30), tint(100, 26, 22))):
            for s, face in ((0.165, "+x"), (-0.165, "-x")):
                m.picture("white", s, y + 0.18 + 0.29 * k, v, 0.2, 0.2, face, c)
    return [(-0.12, 0.12, -0.12, 0.12, -0.3, 5.0)]


def notice(m):
    """A notice board thick with posters."""
    for u in (-0.95, 0.95):
        m.post("RD_render", u, 0, 0.0, 2.2, 0.1, TIMBER)
    m.box("RD_render", -0.9, 0.85, -0.04, 0.9, 2.0, 0.04, tint(94, 78, 60))
    m.box("RD_render", -1.1, 2.15, -0.25, 1.1, 2.22, 0.25, DARK)
    for k, (u, y, name) in enumerate(((-0.6, 1.5, "poster_missing"), (-0.08, 1.42, "poster_strain"), (0.5, 1.5, "poster_evac"), (-0.35, 1.15, "poster_missing"), (0.3, 1.12, "poster_missing"))):
        m.picture(name, u, y, 0.05 + 0.004 * k, 0.4, 0.54)
        m.picture("poster_zone" if k % 2 else "poster_missing", -u, y, -0.05 - 0.004 * k, 0.4, 0.54, "-z")
    return [(-1.0, 1.0, -0.08, 0.08, -0.3, 2.1)]


def shelter(m):
    """A bus shelter, one pane smashed, bags left on the bench."""
    for u in (-1.8, 1.8):
        m.post("RD_render", u, 0.5, 0.0, 2.35, 0.1, DARK)
        m.post("RD_render", u, -0.6, 0.0, 2.35, 0.1, DARK)
    m.box("RD_render", -2.0, 2.35, -0.8, 2.0, 2.45, 0.8, tint(70, 92, 88))
    m.box("RD_render", -1.8, 0.0, -0.64, 1.8, 0.4, -0.58, METAL, "-y")
    m.both("poster_evac", 1.0, 1.35, -0.6, 1.0, 1.35)
    m.box("RD_render", -1.4, 0.45, -0.5, 0.9, 0.52, -0.1, TIMBER)
    for u in (-1.2, 0.7):
        m.box("RD_render", u - 0.04, 0.0, -0.45, u + 0.04, 0.45, -0.15, DARK, "-y +y")
    for u, c in ((-1.0, RED), (-0.4, BLUE)):
        m.box("RD_render", u - 0.24, 0.52, -0.45, u + 0.24, 0.86, -0.17, c, "-y")
    m.picture("papers", 0.4, 0.03, 0.7, 2.4, 1.8, "+y")
    return [(-1.9, 1.9, -0.68, -0.5, -0.3, 2.3)]


def litter(m, kind):
    if kind == 0:
        m.picture("papers", 0, 0.02, 0, 3.4, 2.5, "+y")
    elif kind == 1:
        m.picture("blood", 0, 0.02, 0, 1.5, 1.7, "+y")
        for k in range(4):    # dragged away
            m.picture("blood", 0.2 * k, 0.018, 1.2 + 0.7 * k, 0.5, 0.9, "+y")
    else:
        for u, c in ((-0.5, RED), (0.35, tint(90, 84, 70))):    # a dropped suitcase and its clothes
            m.box("RD_render", u - 0.35, 0.0, -0.22, u + 0.35, 0.22, 0.22, c, "-y")
        for k, c in enumerate((WHITE, BLUE, SAND)):
            with m.at(0.5 * k - 0.4, 0.02 + 0.005 * k, 0.6 + 0.2 * (k % 2), k * 1.1):
                m.quad("RD_render", [(-0.3, 0.01, 0.2), (0.25, 0.05, 0.25), (0.3, 0.02, -0.2), (-0.2, 0.06, -0.25)], c)


# --- town landmarks ---------------------------------------------------------------------------

def clock_tower(m):
    """City A's clock: stone base, brick shaft, four stopped faces, a copper cap. 24 m."""
    stone, brick = tint(150, 146, 132), (0.9, 0.84, 0.8)
    m.box("RD_render", -2.6, 0.0, -2.6, 2.6, 1.0, 2.6, stone, "-y")
    m.box("RD_render", -2.2, 1.0, -2.2, 2.2, 5.0, 2.2, stone, "-y")
    m.box("RD_brick", -1.9, 5.0, -1.9, 1.9, 15.0, 1.9, brick, "-y +y")
    for y in (5.0, 10.0, 15.0):
        m.box("RD_render", -2.25, y - 0.15, -2.25, 2.25, y + 0.2, 2.25, stone)
    m.box("RD_render", -2.1, 15.2, -2.1, 2.1, 18.8, 2.1, stone, "-y")
    for face, u, v in (("+z", 0, 2.12), ("-z", 0, -2.12), ("+x", 2.12, 0), ("-x", -2.12, 0)):
        for y in (6.9, 12.0):
            m.picture("dark", u * 0.905, y, v * 0.905, 0.8, 1.9, face)
        with m.at(0, 17.0, 0, {"+z": 0, "+x": np.pi / 2, "-z": np.pi, "-x": -np.pi / 2}[face]):
            ring = [(1.45 * np.sin(t), 1.45 * np.cos(t)) for t in np.arange(12) * np.pi / 6]
            for k in range(0, 10, 2):
                m.quad("RD_render", [(a, b, 2.13) for a, b in (ring[0], ring[k + 1], ring[k + 2], ring[k + 3])][::-1], tint(196, 192, 172))
            for t in np.arange(12) * np.pi / 6:
                m.beam("RD_render", (1.2 * np.sin(t), 1.2 * np.cos(t), 2.15), (1.4 * np.sin(t), 1.4 * np.cos(t), 2.15), 0.07, DARK, 3)
            m.beam("RD_render", (0, 0, 2.18), (0.5, 0.55, 2.18), 0.12, DARK, 3)    # stopped at ten past one
            m.beam("RD_render", (0, 0, 2.18), (1.0, 0.55, 2.18), 0.08, DARK, 3)
    m.box("RD_render", -2.4, 18.8, -2.4, 2.4, 19.1, 2.4, stone)
    m.drum("RD_render", 0, 0, 19.1, 23.0, 3.1, tint(82, 116, 104), 4, False, 0.0)
    m.post("RD_render", 0, 0, 22.6, 24.6, 0.1, DARK)
    m.picture("door_wood", 0.0, 2.2, 2.21, 1.2, 2.4)
    m.picture("tag_hear", 0.0, 4.2, 2.22, 3.6, 0.9)
    return [(-2.6, 2.6, -2.6, 2.6, -0.3, 19.0)]


def water_tower(m):
    """City B's water tower: a tank on six raking legs with the town's name faded on it. 21 m."""
    legs = [(2.9 * np.sin(t), 2.9 * np.cos(t)) for t in (np.arange(6) + 0.5) * np.pi / 3]
    for (a, b), (c, d) in zip(legs, legs[1:] + legs[:1]):
        m.beam("RD_render", (a * 1.25, 0, b * 1.25), (a, 13.0, b), 0.32, RUST)
        for y in (4.0, 8.5):
            t = 1.25 - 0.25 * y / 13
            m.beam("RD_render", (a * t, y, b * t), (c * t, y, d * t), 0.14, RUST, 3)
        m.beam("RD_render", (a * 1.17, 4.0, b * 1.17), (c * 1.09, 8.5, d * 1.09), 0.07, METAL, 3)
        m.beam("RD_render", (a * 1.09, 8.5, b * 1.09), (c * 1.17, 4.0, d * 1.17), 0.07, METAL, 3)
    m.drum("RD_render", 0, 0, 0.0, 13.2, 0.35, METAL, 6, False)
    m.drum("RD_render", 0, 0, 12.0, 13.2, 1.2, tint(120, 132, 128), 12, False, 3.6)
    m.drum("RD_sheet", 0, 0, 13.2, 18.0, 3.6, tint(132, 146, 142), 12, False)
    m.drum("RD_render", 0, 0, 18.0, 20.2, 3.75, tint(108, 78, 62), 12, False, 0.0)
    m.drum("RD_render", 0, 0, 12.9, 13.05, 4.3, METAL, 12)
    for t in np.arange(12) * np.pi / 6:
        s = t + np.pi / 6
        m.beam("RD_render", (4.25 * np.sin(t), 14.0, 4.25 * np.cos(t)), (4.25 * np.sin(s), 14.0, 4.25 * np.cos(s)), 0.05, METAL, 3)
        m.beam("RD_render", (4.25 * np.sin(t), 13.0, 4.25 * np.cos(t)), (4.25 * np.sin(t), 14.0, 4.25 * np.cos(t)), 0.05, METAL, 3)
    for face, u, v in (("+z", 0, 3.68), ("-z", 0, -3.68)):
        m.picture("tag_help", u, 15.8, v, 5.6, 1.4, face)
    return [(a * 1.12 - 0.4, a * 1.12 + 0.4, b * 1.12 - 0.4, b * 1.12 + 0.4, -0.3, 6.0) for a, b in legs]


def church(m):
    """A village church, shut: nave, porch, belfry with a spire, a few graves. 16 m."""
    wall, slate, trim = tint(168, 160, 138), tint(74, 76, 80), tint(120, 112, 96)
    m.box("RD_render", -3.4, 0.0, -6.5, 3.4, 4.6, 4.5, wall, "-y +y")
    m.box("RD_render", -3.5, 0.0, -6.6, 3.5, 0.6, 4.6, trim, "-y")
    for s in (1, -1):
        c = [(s * 3.8, 4.3, 4.8), (s * 3.8, 4.3, -6.8), (0, 8.0, -6.8), (0, 8.0, 4.8)]
        m.sheet("RD_roof_shingle", c if s > 0 else [c[1], c[0], c[3], c[2]], (0.9, 0.9, 0.95))
        for v in (-4.8, -1.8, 1.2):
            m.picture("dark" if v != 1.2 else "boards", s * 3.42, 2.6, v, 0.9, 2.2, "+x" if s > 0 else "-x")
            m.box("RD_render", s * 3.4, 0.0, v + 1.3, s * 3.9, 3.4, v + 1.7, trim, "-y")
    m.quad("RD_render", [(3.4, 4.6, -6.5), (-3.4, 4.6, -6.5), (-0.01, 7.9, -6.5), (0.01, 7.9, -6.5)], wall)
    m.box("RD_render", -1.7, 0.0, 4.0, 1.7, 9.6, 7.2, wall, "-y")
    m.box("RD_render", -1.85, 9.4, 3.85, 1.85, 9.7, 7.35, trim)
    m.drum("RD_render", 0, 5.6, 9.7, 16.0, 2.5, slate, 4, False, 0.0)
    m.beam("RD_render", (0, 15.6, 5.6), (0, 17.4, 5.6), 0.1, DARK)
    m.beam("RD_render", (-0.45, 16.8, 5.6), (0.45, 16.8, 5.6), 0.1, DARK)
    for u, v, face in ((0, 7.22, "+z"), (1.72, 5.6, "+x"), (-1.72, 5.6, "-x")):
        m.picture("dark", u, 8.0, v, 1.2, 1.7, face)
    m.picture("door_wood", 0.0, 1.35, 7.23, 1.5, 2.7)
    m.picture("tag_dead", 0.0, 3.3, 7.23, 2.8, 0.7)
    m.picture("boards_x", 0.0, 1.5, 7.25, 1.8, 1.2)
    for k, (u, v) in enumerate(((-5.4, 1.0), (-5.6, 3.0), (-5.3, 5.0), (5.4, 2.4), (5.6, 4.6))):
        with m.at(u, 0, v, 0.15 * (-1) ** k):
            m.box("RD_foundation", -0.4, 0.0, -0.08, 0.4, 1.0 - 0.1 * (k % 3), 0.08, (1.3, 1.3, 1.2), "-y")
    for u, v in ((-5.5, 6.6), (5.5, 6.6)):    # the new ones, earth and a stick cross
        m.drum("RD_render", u, v, 0.0, 0.35, 0.95, tint(76, 60, 44), 6, False, 0.0)
        m.beam("RD_render", (u, 0.2, v - 0.8), (u, 1.1, v - 0.8), 0.07, TIMBER)
        m.beam("RD_render", (u - 0.3, 0.8, v - 0.8), (u + 0.3, 0.8, v - 0.8), 0.07, TIMBER)
    return [(-3.5, 3.5, -6.6, 4.5, -0.3, 6.0), (-1.7, 1.7, 4.5, 7.2, -0.3, 9.6)]


def made(maker, *args, ground=True, **kw):
    """(Model, colliders) of one maker."""
    m = Model(ground)
    return m, maker(m, *args, **kw) or []
