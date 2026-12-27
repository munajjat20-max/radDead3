"""Everything between the prison wall and the cell house, but the ground itself (`world_scenes.riot`).

Frame: the yard's middle, u east, v south; the gate is at v +90, the cell house at (0, -48). The plan:
a drive from the gate to the cell house, a ring road round the old pen (u +-42, v 40 and -72), and
outside it the parking and the offices (south), workshop, garden and graves (west), dogs, power,
laundry and refuse (east), the loading dock (north). The outbreak lies over it: the evacuation bus,
the field hospital in the pen, the barricade and the guards' last post.
"""
import numpy as np

from add_civic import INNER, gable
from interiors.common import Area, Furnish, Space
from world_kit import DARK, METAL, tint
from world_landmarks import BLUE, CONCRETE, GREEN, OLIVE, RED, RUST, SAND, TIMBER, WHITE, YELLOW, container, crates, sandbags, tent
from world_props import GLASS, RUBBER, SOOT, bag, board, drums, floodlight, jersey, sedan, trestle, wheels

FU, FV, SEG, HIGH = 97.5, 82.5, 15.0, 3.4    # the inner fence: half sizes, one segment, its height
WEST, EAST, NORTH = -np.pi / 2, np.pi / 2, np.pi    # yaws that turn a front (+v) that way
LAMP, SOIL, STRAW = (1.3, 1.25, 1.1), tint(74, 56, 40), tint(150, 134, 92)
CANVAS, GREY, LEAF = tint(112, 114, 88), tint(118, 122, 122), (tint(70, 92, 46), tint(92, 104, 52), tint(120, 112, 58))
OVERALL, BLACK = tint(178, 92, 40), (0.05, 0.05, 0.05)
FACES = "+x -x +y -y +z -z".split()


def but(face):
    """The `skip` that leaves only `face` of a box."""
    return " ".join(k for k in FACES if k != face)


class Yard(Furnish):
    """Things in the open: darker at the foot, like every model of the island."""

    def __init__(self):
        super().__init__()
        self.m.ground = True

    def solid_box(self, mat, u0, y0, v0, u1, y1, v1, colour, skip="-y"):
        self.m.box(mat, u0, y0, v0, u1, y1, v1, colour, skip)
        self.stop(u0, u1, v0, v1, y0 if y0 > 0.1 else -0.3, y1)

    def mesh_wall(self, a, b, high=HIGH, wired=True, step=3.0):
        """Chain-link between posts from `a` to `b`, along u or v."""
        a, b = np.array(a, float), np.array(b, float)
        length = float(np.abs(b - a).max())
        n, along = max(1, int(round(length / step))), "x" if a[1] == b[1] else "z"
        for k in range(n + 1):
            self.m.post("RD_render", *(a + (b - a) * k / n), 0.0, high + 0.35, 0.09, METAL)
            if k < n:
                c = a + (b - a) * (k + 0.5) / n
                self.m.both("fence", c[0], high / 2, c[1], length / n, high, along)
                if wired:
                    self.m.both("wire", c[0], high + 0.18, c[1], length / n, 0.6, along)
        lo, hi = np.minimum(a, b) - 0.06, np.maximum(a, b) + 0.06
        self.stop(lo[0], hi[0], lo[1], hi[1], -0.3, high)


# --- shells ---------------------------------------------------------------------------------------

def hut(f, hu, hv, h, doors, windows, skin, mat="RD_render", inner=INNER, floor=(0.34, 0.33, 0.31), t=0.16, roof=True):
    """Four walls with openings, both skins, a floor at 0.06 and a flat roof unless `roof` is off.
    `doors`: (side, centre, width, top); `windows`: (side, centre, width, sill, head, cell or "bars")."""
    m = f.m
    for side in ("+v", "-v", "+u", "-u"):
        s, long = (1 if side[0] == "+" else -1), side[1] == "v"
        half, at = (hu, hv) if long else (hv - t, hu)
        back = {"+v": "-z", "-v": "+z", "+u": "-x", "-u": "+x"}[side]
        lo, hi = sorted((s * at, s * (at - t)))

        def piece(a0, a1, y0, y1):
            if a1 - a0 < 0.01 or y1 - y0 < 0.01:
                return
            box = (a0, y0, lo, a1, y1, hi) if long else (lo, y0, a0, hi, y1, a1)
            m.box(mat, *box, skin, back + (" -y" if y0 < 0.1 else "") + (" +y" if y1 > h - 0.01 else ""))
            m.box("RD_render", *box, inner, but(back))

        def wall(a0, a1, base, top):
            f.built.add(len(f.solid))
            f.stop(*((a0, a1, lo, hi) if long else (lo, hi, a0, a1)), base, top)

        holes = sorted([(c - w / 2, c + w / 2, 0.0, top, "door") for d, c, w, top in doors if d == side]
                       + [(c - w / 2, c + w / 2, y0, y1, k) for d, c, w, y0, y1, k in windows if d == side])
        edge = shut = -half
        for a0, a1, y0, y1, kind in holes:
            piece(edge, a0, 0.0, h)
            piece(a0, a1, 0.0, y0)
            piece(a0, a1, y1, h)
            edge = a1
            mid, w = (a0 + a1) / 2, s * (at - t / 2)
            if kind == "door":
                wall(shut, a0, -0.3, h)
                wall(a0, a1, y1, h)
                shut = a1
                continue
            if kind == "bars":
                for a in np.arange(a0 + 0.12, a1, 0.24):
                    m.post("RD_render", *((a, w) if long else (w, a)), y0, y1, 0.035, DARK)
            else:
                m.both(kind, *((mid, (y0 + y1) / 2, w) if long else (w, (y0 + y1) / 2, mid)), a1 - a0, y1 - y0, "x" if long else "z")
            p, q = sorted((s * at, s * (at + 0.07)))    # the sill
            m.box("RD_render", *((a0 - 0.08, y0 - 0.08, p, a1 + 0.08, y0, q) if long else (p, y0 - 0.08, a0 - 0.08, q, y0, a1 + 0.08)), CONCRETE, back)
        piece(edge, half, 0.0, h)
        wall(shut, half, -0.3, h)
    a, b = hu - 0.02, hv - 0.02
    m.quad("RD_render", [(-a, 0.06, b), (a, 0.06, b), (a, 0.06, -b), (-a, 0.06, -b)], floor)
    f.built.add(len(f.solid))
    f.stop(-hu, hu, -hv, hv, -0.3, 0.06)
    if roof:
        m.box("RD_render", -hu - 0.3, h, -hv - 0.3, hu + 0.3, h + 0.2, hv + 0.3, DARK)
        f.built.add(len(f.solid))
        f.stop(-hu, hu, -hv, hv, h, h + 0.2)


def squares(hu, hv):
    """Roofed squares (u, v, half) that cover a hut."""
    n = max(1, int(np.ceil(hu / hv)))
    return [((2 * k + 1 - n) * hu / n, 0.0, hv) for k in range(n)]


# --- small things for the insides -------------------------------------------------------------------

def strip_light(f, u, v, y, w=1.2):
    f.m.box("RD_render", u - w / 2, y - 0.07, v - 0.08, u + w / 2, y, v + 0.08, LAMP, "+y")


def screen(f, u, y, v, yaw=0.0, lit=False):
    """A monitor on its foot, its face to +v."""
    with f.m.at(u, y, v, yaw):
        f.m.box("RD_render", -0.24, 0.1, -0.05, 0.24, 0.44, 0.03, DARK)
        f.m.quad("RD_render", [(-0.21, 0.13, 0.035), (0.21, 0.13, 0.035), (0.21, 0.41, 0.035), (-0.21, 0.41, 0.035)], (0.35, 0.9, 0.8) if lit else GLASS)
        f.m.box("RD_render", -0.12, 0.0, -0.1, 0.12, 0.1, 0.08, DARK, "-y")
        f.m.box("RD_render", -0.2, 0.0, 0.12, 0.2, 0.03, 0.26, GREY, "-y")


def clutter(f, u, y, v, seed, n=4, spread=(0.45, 0.18)):
    """Papers, mugs, books and tins on a surface."""
    rng = np.random.default_rng(seed)
    for k in range(n):
        p, q = u + rng.uniform(-1, 1) * spread[0], v + rng.uniform(-1, 1) * spread[1]
        with f.m.at(p, y, q, rng.uniform(-0.6, 0.6)):
            kind = (k + seed) % 4
            if kind == 0:
                f.m.box("RD_render", -0.11, 0, -0.15, 0.11, 0.02, 0.15, (1.25, 1.2, 1.05), "-y")
            elif kind == 1:
                f.m.drum("RD_render", 0, 0, 0, 0.1, 0.04, (WHITE, RED, BLUE)[rng.integers(3)], 6)
            elif kind == 2:
                f.m.box("RD_render", -0.1, 0, -0.07, 0.1, 0.05, 0.07, (RED, GREEN, BLUE)[rng.integers(3)], "-y")
            else:
                f.m.drum("RD_render", 0, 0, 0, 0.14, 0.045, (SAND, METAL)[rng.integers(2)], 6)


def fallen_chair(f, u, v, y, yaw, colour=TIMBER):
    with f.m.at(u, y, v, yaw):
        f.m.box("RD_render", -0.2, 0.0, -0.02, 0.2, 0.4, 0.02, colour, "-y")
        f.m.box("RD_render", -0.2, 0.0, 0.02, 0.2, 0.04, 0.45, colour, "-y")
        for a in (-0.17, 0.17):
            for h in (0.03, 0.36):
                f.m.beam("RD_render", (a, h, 0), (a, h, -0.42), 0.035, DARK, 3)
    f.mark(u, v, y)


def cabinet(f, u, v, y, yaw=0.0, colour=GREY, open_=0):
    """A four-drawer filing cabinet, drawer `open_` pulled out, its front to +v."""
    with f.m.at(u, y, v, yaw):
        f.m.box("RD_render", -0.23, 0, -0.3, 0.23, 1.32, 0.3, colour, "-y")
        for k in range(4):
            d = 0.28 if k == open_ - 1 else 0.02
            f.m.box("RD_render", -0.2, 0.05 + 0.32 * k, 0.3, 0.2, 0.33 + 0.32 * k, 0.3 + d, [c * 0.82 for c in colour], "-z")
            f.m.box("RD_render", -0.06, 0.2 + 0.32 * k, 0.3 + d, 0.06, 0.23 + 0.32 * k, 0.33 + d, DARK, "-z")
    a, b = (0.23, 0.3) if abs(np.cos(yaw)) > 0.7 else (0.3, 0.23)
    f.stop(u - a, u + a, v - b, v + b, y, y + 1.32)


def cot(m, u, y, v, yaw=0.0, cloth=CANVAS, blanket=None):
    """A folding field bed, 0.75 by 1.95, sagging; its head at -v."""
    with m.at(u, y, v, yaw):
        for s in (-1, 1):
            m.beam("RD_render", (s * 0.36, 0.42, -0.98), (s * 0.36, 0.42, 0.98), 0.05, TIMBER, 4)
            for q in (-0.7, 0.7):
                m.beam("RD_render", (s * 0.36, 0.42, q), (-s * 0.3, 0.0, q), 0.04, DARK, 3)
        for a0, a1, h0, h1 in ((-0.36, 0.0, 0.42, 0.35), (0.0, 0.36, 0.35, 0.42)):
            m.quad("RD_render", [(a0, h0, 0.95), (a1, h1, 0.95), (a1, h1, -0.95), (a0, h0, -0.95)], cloth)
        m.box("RD_render", -0.24, 0.37, -0.92, 0.24, 0.48, -0.6, (1.0, 0.98, 0.88), "-y")
        if blanket:
            m.box("RD_render", -0.34, 0.38, -0.25, 0.34, 0.49, 0.9, blanket, "-y")
            m.quad("RD_render", [(0.36, 0.05, 0.7), (0.36, 0.08, -0.1), (0.345, 0.48, -0.2), (0.345, 0.48, 0.8)], [c * 0.8 for c in blanket])


# --- fences, masts, the gate ------------------------------------------------------------------------

def fence():
    f = Yard()
    f.mesh_wall((-SEG / 2, 0), (SEG / 2, 0))
    f.m.box("RD_render", -SEG / 2, 0, -0.14, SEG / 2, 0.16, 0.14, CONCRETE, "-y +x -x")
    f.m.both("danger", 1.5, 1.9, 0.0, 1.6, 0.24)
    return f


def fence_cut():
    """The same 15 m, 3 m of it cut and peeled back by a crowd."""
    f = Yard()
    for a, b in ((-SEG / 2, -1.5), (1.5, SEG / 2)):
        f.mesh_wall((a, 0), (b, 0))
        f.m.box("RD_render", a, 0, -0.14, b, 0.16, 0.14, CONCRETE, "-y")
    f.m.cell("fence", [(-1.5, 0.05, 0.0), (-0.9, 0.05, 1.5), (-1.0, 2.2, 1.0), (-1.5, 3.3, 0.0)])
    f.m.cell("fence", [(-0.9, 0.05, 1.5), (-1.5, 0.05, 0.0), (-1.5, 3.3, 0.0), (-1.0, 2.2, 1.0)])
    f.m.cell("fence", [(1.5, 0.05, 0.0), (0.9, 0.04, -1.6), (1.1, 2.0, -1.2), (1.5, 3.3, 0.0)])
    f.m.cell("fence", [(0.9, 0.04, -1.6), (1.5, 0.05, 0.0), (1.5, 3.3, 0.0), (1.1, 2.0, -1.2)])
    f.m.beam("RD_render", (-1.5, HIGH + 0.2, 0), (0.3, 0.6, 0.5), 0.04, METAL, 3)
    f.m.picture("blood", 0.2, 0.05, 0.6, 1.3, 1.6, "+y")
    f.m.sheet("RD_render", [(-0.5, 0.03, -1.0), (0.4, 0.05, -0.9), (0.5, 0.12, -1.7), (-0.3, 0.04, -1.8)], OVERALL)
    f.mark(0, -1.4, 0.0)
    return f


def mast():
    """An 8 m lamp mast with two floodlights, a camera and its box."""
    f = Yard()
    m = f.m
    m.box("RD_render", -0.3, 0, -0.3, 0.3, 0.45, 0.3, CONCRETE, "-y")
    m.drum("RD_render", 0, 0, 0.45, 8.0, 0.13, METAL, 6, False, 0.07)
    m.beam("RD_render", (-0.9, 7.9, 0), (0.9, 7.9, 0), 0.08, METAL, 4)
    for s in (-0.7, 0.7):
        m.beam("RD_render", (s, 7.75, -0.05), (s, 7.5, 0.4), 0.42, DARK, 4, True)
        m.quad("RD_render", [(s - 0.17, 7.32, 0.33), (s + 0.17, 7.32, 0.33), (s + 0.17, 7.6, 0.5), (s - 0.17, 7.6, 0.5)], LAMP)
    m.beam("RD_render", (0, 4.4, 0), (0, 4.4, 0.6), 0.06, METAL, 3)
    m.beam("RD_render", (0, 4.32, 0.4), (0, 4.12, 0.95), 0.18, WHITE, 4, True)
    m.box("RD_render", -0.16, 1.1, 0.1, 0.16, 1.7, 0.28, GREY, "-z")
    f.stop(-0.3, 0.3, -0.3, 0.3, -0.3, 8.0)
    return f


def leaf(m, w, h=3.9):
    """A gate leaf, 0..w along u: frame, mesh and a brace."""
    m.both("fence", w / 2, h / 2 + 0.1, 0, w, h)
    for y in (0.12, h / 2, h + 0.1):
        m.beam("RD_render", (0, y, 0), (w, y, 0), 0.09, YELLOW if y == h / 2 else METAL, 4)
    for u in (0.0, w):
        m.beam("RD_render", (u, 0.08, 0), (u, h + 0.14, 0), 0.09, METAL, 4)
    m.beam("RD_render", (0, 0.12, 0), (w, h, 0), 0.06, METAL, 3)


def sally():
    """The vehicle lock, in the yard's frame: outer gate rolled open, inner gate rammed off its rail."""
    f = Yard()
    m = f.m
    f.mesh_wall((-4.6, 70), (-4.6, 83.6), 4.2)
    f.mesh_wall((-4.6, 85.4), (-4.6, 88.9), 4.2)
    f.mesh_wall((4.6, 70), (4.6, 88.9), 4.2)
    f.mesh_wall((-7.0, 88.9), (-4.6, 88.9), 4.2)
    f.mesh_wall((4.6, 88.9), (5.1, 88.9), 4.2)
    f.mesh_wall((6.5, 88.9), (7.0, 88.9), 4.2)
    f.mesh_wall((-7.5, 82.5), (-4.6, 82.5))
    f.mesh_wall((4.6, 82.5), (8.0, 82.5))
    for c in ([(-4.6, 0.05, 83.6), (-5.6, 0.05, 83.9), (-5.2, 2.4, 83.8), (-4.6, 3.9, 83.6)],):    # torn beside the gate
        m.cell("fence", c)
        m.cell("fence", [c[1], c[0], c[3], c[2]])
    with m.at(5.1, 0, 88.9, 1.9):    # the walkers' gate, left open
        leaf(m, 1.3, 2.2)
    for v, sign in ((88.9, "vehicle_bay"), (70.0, "stop")):    # the two gantries
        for s in (-1, 1):
            f.solid_box("RD_render", s * 4.45 - 0.16, 0, v - 0.16, s * 4.45 + 0.16, 5.3, v + 0.16, GREY)
            m.beam("RD_render", (s * 4.45, 4.3, v), (s * 3.5, 5.2, v), 0.1, GREY, 3)
        m.box("RD_render", -4.6, 5.2, v - 0.14, 4.6, 5.5, v + 0.14, GREY)
        m.box("RD_render", -2.7, 5.5, v - 0.05, 2.7, 6.2, v + 0.03, DARK)
        m.picture(sign, 0, 5.85, v + 0.04, 5.3, 0.66)
        m.picture("lockdown" if v > 80 else "vehicle_bay", 0, 5.85, v - 0.06, 5.3, 0.66, "-z")
        m.box("RD_render", -4.4, 0.0, v - 0.05, 4.4, 0.055, v + 0.05, RUST, "-y")    # the rail
        for s, c in ((3.2, tint(190, 40, 30)), (3.6, tint(60, 120, 60))):    # signal lamps
            m.box("RD_render", s - 0.13, 4.8, v + 0.14, s + 0.13, 5.1, v + 0.3, DARK, "-z")
            m.quad("RD_render", [(s - 0.09, 4.85, v + 0.31), (s + 0.09, 4.85, v + 0.31), (s + 0.09, 5.05, v + 0.31), (s - 0.09, 5.05, v + 0.31)], c)
    with m.at(-13.3, 0, 89.28):    # rolled aside along the wall
        leaf(m, 8.8)
    f.stop(-13.3, -4.5, 89.2, 89.4, -0.3, 4.1)
    with m.at(-4.3, 0, 69.8, 1.35):    # the inner gate: one half swung in, bent
        leaf(m, 4.2)
    f.stop(-4.35, -3.35, 65.6, 69.8, -0.3, 4.0)
    flat = [(0.4, 0.06, 68.4), (4.0, 0.07, 69.0), (4.4, 0.45, 65.4), (0.9, 0.06, 64.6)]    # the other half, driven over
    m.cell("fence", flat)
    m.cell("fence", [flat[1], flat[0], flat[3], flat[2]])
    for a, b in ((0, 1), (1, 2), (2, 3), (3, 0), (0, 2)):
        m.beam("RD_render", flat[a], flat[b], 0.08, YELLOW if (a, b) == (0, 2) else METAL, 4)
    f.marks += [(0.5, 0.9, 64.6, 68.4, 0.0), (4.0, 4.4, 65.4, 69.0, 0.0)]    # its two uprights only
    # the search pit under its grating, a mirror on wheels, high mirrors, the arm
    m.quad("RD_render", [(-0.7, 0.055, 82.6), (0.7, 0.055, 82.6), (0.7, 0.055, 76.4), (-0.7, 0.055, 76.4)], YELLOW)
    m.quad("RD_render", [(-0.55, 0.062, 82.45), (0.55, 0.062, 82.45), (0.55, 0.062, 76.55), (-0.55, 0.062, 76.55)], BLACK)
    for v in np.arange(76.8, 82.4, 0.4):
        m.box("RD_render", -0.55, 0.062, v, 0.55, 0.075, v + 0.07, METAL, "-y +x -x")
    f.marks.append((-0.7, 0.7, 76.4, 82.6, 0.0))
    m.beam("RD_render", (3.6, 0.1, 79.0), (3.0, 1.0, 79.9), 0.04, METAL, 3)
    m.box("RD_render", 3.2, 0.06, 78.2, 3.95, 0.1, 79.0, DARK)
    m.quad("RD_render", [(3.25, 0.11, 78.95), (3.9, 0.11, 78.95), (3.9, 0.13, 78.25), (3.25, 0.13, 78.25)], (0.9, 1.0, 1.05))
    f.mark(3.5, 78.8, 0.0)
    for v in (74.0, 85.0):
        m.beam("RD_render", (4.6, 4.2, v), (3.7, 4.0, v), 0.05, METAL, 3)
        m.sheet("RD_render", [(3.3, 3.5, v - 0.4), (3.3, 3.5, v + 0.4), (3.9, 4.1, v + 0.4), (3.9, 4.1, v - 0.4)], (0.8, 0.9, 0.95))
    f.solid_box("RD_render", 3.9, 0, 72.0, 4.4, 1.1, 72.5, YELLOW)
    a, b = np.array((3.9, 1.0, 72.25)), np.array((2.2, 5.0, 72.25))
    for k in range(6):
        m.beam("RD_render", a + (b - a) * k / 6, a + (b - a) * (k + 1) / 6, 0.1, WHITE if k % 2 else RED, 4)
    m.picture("blood", -2.6, 0.06, 73.6, 1.8, 2.2, "+y")
    m.picture("papers", 2.2, 0.06, 74.8, 2.6, 1.9, "+y")
    m.box("RD_render", -4.54, 0.8, 75.1, -4.5, 1.9, 78.9, tint(120, 116, 100), "-x")
    m.picture("tag_out", -4.49, 1.35, 77.0, 3.6, 0.9, "+x")
    return f


def gatehouse():
    """Between strip and yard: the walkers' way in. Its fence closes the gap to the east."""
    f = Yard()
    hut(f, 5.0, 3.2, 3.0, [("+v", -2.6, 1.3, 2.25), ("-v", -2.6, 1.3, 2.25)],
        [("+v", 2.0, 3.0, 1.0, 2.2, "bars"), ("-v", 2.4, 2.4, 1.0, 2.2, "bars"), ("-u", 0.0, 2.2, 1.0, 2.2, "bars"), ("+u", 0.4, 1.4, 1.0, 2.2, "boards_x")],
        (0.84, 0.8, 0.76), "RD_brick")
    f.mesh_wall((5.0, 0), (9.5, 0))
    m = f.m
    for s in (-1, 1):    # canopies
        m.box("RD_render", -4.4, 2.5, s * 3.2, -0.8, 2.62, s * 4.2, DARK)
    m.picture("visits", 2.0, 2.6, 3.22, 3.6, 0.45)
    m.picture("control", 2.4, 2.6, -3.22, 3.4, 0.42, "-z")
    m.post("RD_render", 3.8, -2.0, 3.2, 6.6, 0.07, DARK)
    for k in range(3):
        m.beam("RD_render", (3.3 + 0.1 * k, 6.3 - 0.4 * k, -2.0), (4.3 - 0.1 * k, 6.3 - 0.4 * k, -2.0), 0.04, DARK, 3)
    m.box("RD_render", -1.0, 3.2, -1.0, 0.4, 3.9, 0.2, METAL, "-y")
    m.picture("vent", -0.3, 3.55, 0.21, 0.6, 0.6)
    m.post("RD_render", 4.2, 2.6, 3.2, 3.8, 0.1, METAL)
    m.beam("RD_render", (4.2, 3.9, 2.5), (4.4, 4.1, 3.2), 0.5, METAL, 6, True)
    m.sheet("RD_render", [(-3.25, 0.06, -3.2), (-3.5, 0.06, -4.4), (-3.5, 2.2, -4.4), (-3.25, 2.2, -3.2)], GREEN)
    m.box("RD_render", 0.6, 0, 3.24, 3.6, 0.27, 3.75, SAND, "-y -z")    # sandbags under the window
    m.box("RD_render", 0.8, 0.27, 3.24, 3.3, 0.52, 3.65, [c * 0.9 for c in SAND], "-y -z")
    f.stop(0.6, 3.6, 3.2, 3.75, -0.3, 0.52)
    return f


def gatehouse_in():
    f, y = Furnish(), 0.06
    m = f.m
    f.wall((-0.6, -3.04), (-0.6, 3.04), y, [(-2.6, -1.5)], high=2.92)
    for u in (-3.3, -1.9):    # the metal detector
        m.box("RD_render", u - 0.07, y, -0.35, u + 0.07, y + 2.1, 0.35, GREY, "-y")
        f.stop(u - 0.07, u + 0.07, -0.35, 0.35, y, y + 2.1)
    m.box("RD_render", -3.37, y + 2.1, -0.35, -1.83, y + 2.3, 0.35, GREY)
    m.box("RD_render", -2.9, y + 2.14, 0.35, -2.3, y + 2.26, 0.37, tint(190, 50, 36), "-z")
    f.table(-1.18, 0.7, y, 0.8, 2.6, 0.85, METAL)    # the belt with its trays
    for k, v in enumerate((-0.3, 0.45, 1.3)):
        m.box("RD_render", -1.45, y + 0.86, v - 0.22, -0.95, y + 0.97, v + 0.22, GREY if k else BLUE, "-y")
    m.box("RD_render", -1.55, y + 0.86, 1.55, -0.85, y + 1.5, 1.98, DARK, "-y")
    clutter(f, -1.2, y + 0.98, 0.45, 5, 3, (0.15, 0.1))
    for v in (-2.0, -1.4, 1.0, 1.6):    # visitors' lockers, one forced
        m.box("RD_render", -4.82, y, v - 0.3, -4.35, y + 1.85, v + 0.3, BLUE, "-y -x")
        for k in range(3):
            if v == 1.0 and k == 1:
                m.quad("RD_render", [(-4.34, y + 0.7, v + 0.26), (-4.34, y + 0.7, v - 0.26), (-4.34, y + 1.2, v - 0.26), (-4.34, y + 1.2, v + 0.26)], (0.04, 0.04, 0.04))
                m.sheet("RD_render", [(-4.34, y + 0.7, v - 0.26), (-3.95, y + 0.7, v - 0.5), (-3.95, y + 1.2, v - 0.5), (-4.34, y + 1.2, v - 0.26)], BLUE)
            else:
                m.box("RD_render", -4.35, y + 0.08 + 0.6 * k, v - 0.26, -4.32, y + 0.6 + 0.6 * k, v + 0.26, [c * 0.75 for c in BLUE], "-x")
        f.stop(-4.82, -4.35, v - 0.3, v + 0.3, y, y + 1.85)
    f.bench(-4.55, -0.2, y, 1.4, "z")
    m.picture("poster_missing", -4.82, y + 1.6, -0.45, 0.42, 0.56, "+x")
    m.picture("poster_zone", -4.82, y + 1.55, 0.2, 0.42, 0.56, "+x")
    m.picture("intake", -0.67, y + 1.75, 1.0, 2.2, 0.28, "-x")
    f.litter(-2.7, 1.7, y, "papers", 1.8, 1.4)
    f.litter(-2.4, -1.4, y, "blood", 1.0, 1.3)
    f.mark(-2.7, 1.7, y)
    f.mark(-2.6, -1.5, y)
    # the office
    f.table(2.0, 2.6, y, 3.6, 0.75, 0.78, TIMBER)
    for k, u in enumerate((0.7, 1.3, 1.9, 2.8)):
        screen(f, u, y + 0.78, 2.7, np.pi + (k - 1.5) * -0.12, lit=k == 2)
    m.box("RD_render", 3.2, y + 0.78, 2.4, 3.6, y + 1.05, 2.8, OLIVE, "-y")    # the radio, its handset off
    m.beam("RD_render", (3.25, y + 0.95, 2.4), (2.9, y + 0.3, 2.15), 0.03, DARK, 3)
    clutter(f, 2.4, y + 0.79, 2.35, 3, 5, (1.2, 0.08))
    f.chair(1.4, 1.75, y, 2.9)
    fallen_chair(f, 2.7, 1.2, y, 0.7)
    cabinet(f, 4.5, 1.9, y, WEST, open_=3)
    cabinet(f, 4.5, 1.4, y, WEST)
    f.lockers(1.4, 2.9, -3.0, y, tint(84, 96, 84))
    m.box("RD_render", 3.4, y, -3.0, 4.2, y + 1.5, -2.45, OLIVE, "-y")    # the gun safe, open and empty
    m.box("RD_render", 3.46, y + 0.06, -2.46, 4.14, y + 1.44, -2.44, (0.04, 0.04, 0.04), "-z")
    m.sheet("RD_render", [(4.2, y + 0.05, -2.45), (4.55, y + 0.05, -1.8), (4.55, y + 1.45, -1.8), (4.2, y + 1.45, -2.45)], OLIVE)
    f.stop(3.4, 4.2, -3.0, -2.45, y, y + 1.5)
    m.box("RD_render", 4.72, y + 1.1, -1.3, 4.82, y + 1.9, -0.3, DARK)    # key board, one hook bare
    for k in range(12):
        if k != 7:
            m.box("RD_render", 4.68, y + 1.65 - 0.28 * (k // 4), -1.15 + 0.23 * (k % 4), 4.72, y + 1.8 - 0.28 * (k // 4), -1.09 + 0.23 * (k % 4), YELLOW, "+x")
    m.picture("panel", -0.53, y + 1.6, 0.6, 1.4, 0.8, "+x")
    f.table(-0.1, 0.0, y, 0.7, 1.3, 0.74)
    clutter(f, -0.1, y + 0.75, 0.0, 8, 5, (0.2, 0.45))
    m.drum("RD_render", 0.1, -0.4, y + 0.74, y + 1.0, 0.09, METAL, 6)
    cot(m, 3.4, y, -0.6, EAST, blanket=OLIVE)
    f.stop(2.4, 4.4, -1.0, -0.2, y, y + 0.45)
    f.litter(1.6, 0.4, y, "papers", 2.2, 1.6)
    f.mark(1.5, 0.4, y)
    f.mark(1.2, -1.2, y)
    for u, v in ((-2.7, 1.2), (2.0, 0.6)):
        strip_light(f, u, v, 2.98)
    return f


# --- the workshop -------------------------------------------------------------------------------------

def workshop():
    f = Yard()
    skin = (0.86, 0.82, 0.78)
    hut(f, 11.0, 6.0, 4.2, [("+v", -5.0, 3.6, 3.2), ("+v", 7.2, 1.3, 2.25), ("-u", -3.0, 1.3, 2.25)],
        [("+v", 0.6, 3.0, 1.9, 3.2, "bars"), ("+v", 3.9, 2.2, 1.9, 3.2, "bars"), ("+u", 0.0, 2.6, 1.9, 3.2, "bars"), ("-u", 2.4, 2.6, 1.9, 3.2, "bars")]
        + [("-v", u, 2.6, 2.3, 3.4, "bars") for u in (-8.4, -4.4, -0.4, 5.0, 8.8)], skin, "RD_brick", roof=False)
    m = f.m
    gable(m, 11.0, 6.0, 4.2, 1.7, "RD_sheet", RUST, "RD_brick", skin)
    f.built.add(len(f.solid))
    f.stop(-11.0, 11.0, -6.0, 6.0, 4.3, 4.6)
    for u in np.arange(-8.0, 9.0, 4.0):    # roof frames
        m.beam("RD_render", (u, 4.15, -5.9), (u, 4.15, 5.9), 0.14, RUST, 4)
        for s in (-1, 1):
            m.beam("RD_render", (u, 4.15, s * 5.9), (u, 5.7, 0), 0.14, RUST, 3)
        m.beam("RD_render", (u, 4.15, 0), (u, 5.7, 0), 0.1, RUST, 3)
    m.box("RD_sheet", -6.9, 3.1, 6.0, -3.1, 3.7, 6.25, METAL, "-z")    # the roller door, stuck half up
    m.box("RD_sheet", -6.8, 2.5, 5.88, -3.2, 3.2, 5.94, GREY)
    m.picture("workshops", 2.2, 3.7, 6.03, 6.4, 0.6)
    for u in (-3.0, 3.0):
        m.drum("RD_sheet", u, -1.5, 5.3, 6.9, 0.35, METAL, 8)
    m.beam("RD_render", (10.4, 0, -6.2), (10.4, 5.6, -6.2), 0.3, METAL, 6)    # the dust pipe and its hopper
    m.drum("RD_sheet", 8.8, -7.4, 1.4, 3.8, 0.8, METAL, 8)
    m.drum("RD_sheet", 8.8, -7.4, 0.3, 1.4, 0.15, METAL, 8, False, 0.8)
    m.beam("RD_render", (8.8, 3.6, -7.4), (10.4, 4.6, -6.2), 0.3, METAL, 6)
    f.stop(8.0, 9.6, -8.2, -6.6, -0.3, 3.8)
    for a in (-0.6, 0.6):
        for b in (-0.6, 0.6):
            m.post("RD_render", 8.8 + a, -7.4 + b, 0, 1.6, 0.08, DARK)
    return f


def workbench(f, u, v, y, seed, along="x"):
    """A heavy bench 2.0 by 0.8 with a shelf, a vice and tools."""
    w, d = (1.0, 0.4) if along == "x" else (0.4, 1.0)
    m, dark = f.m, [c * 0.7 for c in TIMBER]
    m.box("RD_render", u - w, y + 0.82, v - d, u + w, y + 0.92, v + d, TIMBER)
    m.box("RD_render", u - w + 0.1, y + 0.25, v - d + 0.08, u + w - 0.1, y + 0.29, v + d - 0.08, dark)
    for a in (-1, 1):
        for b in (-1, 1):
            m.post("RD_render", u + a * (w - 0.08), v + b * (d - 0.08), y, y + 0.82, 0.1, dark)
    f.stop(u - w, u + w, v - d, v + d, y, y + 0.92)
    rng = np.random.default_rng(seed)
    with m.at(u, y + 0.92, v, 0.0 if along == "x" else np.pi / 2):
        m.box("RD_render", -0.85, 0, 0.1, -0.6, 0.18, 0.42, BLUE, "-y")
        m.box("RD_render", -0.87, 0.18, 0.2, -0.58, 0.26, 0.26, METAL)
        m.beam("RD_render", (-0.72, 0.1, 0.42), (-0.72, 0.1, 0.6), 0.04, METAL, 3)
        for k in range(5):
            with m.at(rng.uniform(-0.4, 0.8), 0, rng.uniform(-0.25, 0.25), rng.uniform(0, 3)):
                if k % 3 == 0:    # hammer
                    m.beam("RD_render", (-0.15, 0.03, 0), (0.15, 0.03, 0), 0.03, TIMBER, 3)
                    m.box("RD_render", 0.13, 0, -0.06, 0.18, 0.05, 0.06, DARK, "-y")
                elif k % 3 == 1:    # saw
                    m.quad("RD_render", [(-0.2, 0.012, 0.06), (0.22, 0.012, 0.02), (0.22, 0.012, -0.06), (-0.2, 0.012, -0.06)], (0.9, 0.9, 0.9))
                    m.box("RD_render", -0.32, 0, -0.06, -0.2, 0.03, 0.05, RED, "-y")
                else:
                    m.box("RD_render", -0.18, 0, -0.05, 0.2, 0.06, 0.05, STRAW, "-y")
        for _ in range(3):    # shavings
            p, q = rng.uniform(-0.8, 0.8), rng.uniform(-0.25, 0.25)
            m.quad("RD_render", [(p - 0.12, 0.006, q + 0.1), (p + 0.1, 0.006, q + 0.12), (p + 0.14, 0.006, q - 0.08), (p - 0.1, 0.006, q - 0.1)], STRAW)


def coffin(m, u, y, v, yaw, lid=True):
    """A plank coffin, 1.9 long, shouldered."""
    out = [(-0.17, -0.95), (-0.33, -0.45), (-0.2, 0.95), (0.2, 0.95), (0.33, -0.45), (0.17, -0.95)]    # counter-clockwise from above
    with m.at(u, y, v, yaw):
        for (a, b), (c, d) in zip(out, out[1:] + out[:1]):
            m.sheet("RD_render", [(a, 0, b), (c, 0, d), (c, 0.38, d), (a, 0.38, b)], STRAW)
        h, tone = (0.39, TIMBER) if lid else (0.03, DARK)
        for i in ((0, 1, 4, 5), (1, 2, 3, 4)):
            m.quad("RD_render", [(out[k][0], h, out[k][1]) for k in i], tone)


def crates_in(f, u, v, y, n=3):
    with f.m.at(0, y, 0):
        b = crates(f.m, u, v, n, TIMBER, int(abs(u * 10)))
    f.stop(*b[:4], y, b[5] + y)


def workshop_in():
    """Main shop (they were building coffins), sewing room, the tool crib with its foreman's desk."""
    f, y = Furnish(), 0.06
    m = f.m
    f.wall((3.5, -5.84), (3.5, 5.84), y, [(-3.4, -2.2), (2.2, 3.4)], high=3.6)
    f.wall((3.5, 0.3), (10.84, 0.3), y, [(8.4, 9.6)], high=3.6)
    # main shop
    for k, (u, v, along) in enumerate(((-8.9, 0.2, "x"), (-8.9, 2.9, "x"), (-1.0, 3.2, "x"), (0.9, -0.6, "z"))):
        workbench(f, u, v, y, k + 20, along)
    for a in (-9.9, -8.6, -7.3, -6.0):    # the lumber rack on the back wall
        m.post("RD_render", a, -5.0, y, y + 2.2, 0.09, RUST)
        for k in range(3):
            m.beam("RD_render", (a, y + 0.35 + 0.7 * k, -5.75), (a, y + 0.35 + 0.7 * k, -5.0), 0.07, RUST, 4)
    for k in range(3):
        for j in range(5 - k):
            h = y + 0.39 + 0.7 * k + 0.05 * (j % 2)
            m.box("RD_render", -10.3 + 0.13 * j, h, -5.7 + 0.14 * j, -5.7 - 0.2 * ((j + k) % 3), h + 0.09, -5.58 + 0.14 * j, (STRAW, TIMBER, SAND)[(j + k) % 3], "-y")
    f.stop(-10.3, -5.7, -5.8, -4.95, y, y + 2.2)
    m.box("RD_render", -4.9, y, -3.1, -3.1, y + 0.8, -1.9, GREEN, "-y")    # the table saw
    m.box("RD_render", -5.2, y + 0.8, -3.3, -2.8, y + 0.88, -1.7, (0.7, 0.7, 0.68))
    ring = [(0.24 * np.cos(t), 0.24 * np.sin(t)) for t in np.arange(5) * np.pi / 4]
    m.sheet("RD_render", [(-4.0 + a, y + 0.88 + b, -2.5) for a, b in (ring[0], ring[1], ring[3], ring[4])], (0.95, 0.95, 0.95))
    m.box("RD_render", -5.5, y + 0.9, -2.2, -3.6, y + 0.94, -1.9, STRAW)
    f.stop(-5.2, -2.8, -3.3, -1.7, y, y + 0.88)
    m.box("RD_render", -1.7, y, -5.7, -0.9, y + 0.7, -5.0, GREY, "-y")    # pillar drill
    m.drum("RD_render", -1.3, -5.45, y + 0.7, y + 2.0, 0.07, METAL, 6)
    m.box("RD_render", -1.5, y + 1.55, -5.6, -1.1, y + 2.0, -4.95, GREEN)
    m.drum("RD_render", -1.3, -5.05, y + 1.2, y + 1.55, 0.03, METAL, 4)
    m.box("RD_render", -1.55, y + 0.95, -5.35, -1.05, y + 1.0, -4.85, METAL)
    f.stop(-1.7, -0.9, -5.7, -4.95, y, y + 2.0)
    m.box("RD_render", 0.4, y, -5.7, 2.6, y + 0.75, -5.05, GREEN, "-y")    # the lathe
    m.box("RD_render", 0.4, y + 0.75, -5.65, 0.95, y + 1.25, -5.1, GREEN, "-y")
    m.box("RD_render", 2.25, y + 0.75, -5.55, 2.55, y + 1.1, -5.2, GREEN, "-y")
    m.beam("RD_render", (0.95, y + 1.02, -5.38), (2.25, y + 1.02, -5.38), 0.13, STRAW, 6)
    f.stop(0.4, 2.6, -5.7, -5.05, y, y + 1.25)
    for u, v, yaw, lid in ((-2.4, 0.4, 0.1, True), (-1.4, 0.5, -0.06, True), (-3.6, 0.3, 0.2, False)):    # coffins on trestles
        for q in (-0.6, 0.6):
            m.box("RD_render", u - 0.35, y, v + q - 0.04, u + 0.35, y + 0.42, v + q + 0.04, TIMBER, "-y")
        coffin(m, u, y + 0.42, v, yaw, lid)
        f.stop(u - 0.35, u + 0.35, v - 0.95, v + 0.95, y, y + 0.8)
    for k in range(3):
        coffin(m, -9.6 + 0.05 * k, y + 0.4 * k, -2.4, 0.03 * k)
    f.stop(-9.95, -9.25, -3.35, -1.45, y, y + 1.2)
    for k in range(5):    # stick crosses leaning on the wall, ready
        m.beam("RD_render", (-10.2, y, 4.2 + 0.28 * k), (-10.75, y + 1.3, 4.2 + 0.28 * k), 0.06, STRAW, 4)
        m.beam("RD_render", (-10.6, y + 0.95, 4.08 + 0.28 * k), (-10.6, y + 0.95, 4.4 + 0.28 * k), 0.06, STRAW, 4)
    f.marks.append((-10.8, -10.2, 4.0, 5.5, y))
    m.box("RD_render", 3.36, y + 1.0, -1.7, 3.43, y + 2.2, 1.7, tint(196, 190, 168))    # the shadow board: outlines without tools
    for k in range(10):
        v, h = -1.45 + 0.32 * k, 0.55 + 0.25 * (k % 3)
        m.box("RD_render", 3.33, y + 2.05 - h, v, 3.36, y + 2.05, v + 0.12, DARK if k in (1, 6) else tint(140, 60, 44), "+x")
    m.drum("RD_render", 2.7, 4.6, y, y + 0.95, 0.3, BLUE, 8)
    f.stop(2.4, 3.0, 4.3, 4.9, y, y + 0.95)
    m.beam("RD_render", (1.0, y + 0.5, 5.35), (2.1, y + 0.5, 5.35), 0.6, RED, 8, True)    # the compressor
    m.box("RD_render", 1.25, y + 0.8, 5.15, 1.8, y + 1.15, 5.55, DARK, "-y")
    f.stop(1.0, 2.1, 5.05, 5.65, y, y + 1.15)
    m.beam("RD_render", (1.0, y + 0.04, 5.2), (-0.6, y + 0.04, 4.4), 0.05, YELLOW, 3)
    f.mesh("toolbox", -8.2, y + 0.92, 2.9, 0.3, stop=False)
    for u, v, w, d in ((-4.0, -1.0, 1.9, 1.2), (-1.6, -4.0, 1.6, 1.1), (-6.8, 1.5, 1.5, 1.8), (1.6, -3.6, 1.4, 1.0), (-8.0, -1.0, 1.6, 0.9), (-3.0, 4.6, 1.3, 1.0)):    # sawdust
        m.quad("RD_render", [(u - w / 2, y + 0.01, v + d * 0.4), (u + w * 0.4, y + 0.01, v + d / 2), (u + w / 2, y + 0.01, v - d * 0.4), (u - w * 0.35, y + 0.01, v - d / 2)], STRAW)
        f.mark(u, v, y, 0.4)
    f.litter(-5.6, 3.6, y, "blood", 1.4, 1.6)
    f.mark(-5.6, 3.6, y)
    crates_in(f, -7.9, 5.1, y)
    # the sewing room
    for k, (u, v) in enumerate(((5.6, -1.2), (7.7, -1.2), (5.6, -3.1), (7.7, -3.1))):
        f.table(u, v, y, 1.1, 0.6, 0.75, tint(150, 140, 120))
        m.box("RD_render", u - 0.05, y + 0.76, v - 0.1, u + 0.38, y + 0.82, v + 0.1, DARK, "-y")    # a sewing machine
        m.box("RD_render", u + 0.24, y + 0.82, v - 0.07, u + 0.38, y + 1.06, v + 0.07, DARK, "-y")
        m.box("RD_render", u - 0.05, y + 0.98, v - 0.06, u + 0.24, y + 1.06, v + 0.06, DARK)
        m.quad("RD_render", [(u - 0.5, y + 0.77, v + 0.25), (u - 0.1, y + 0.78, v + 0.28), (u - 0.1, y + 0.78, v - 0.2), (u - 0.45, y + 0.77, v - 0.25)], (OVERALL, WHITE)[k % 2])
        if k == 2:
            fallen_chair(f, u, v + 0.75, y, 2.2)
        else:
            f.chair(u + 0.05, v + 0.62, y, np.pi + 0.3 * (k - 1.5))
    for k in range(4):    # rolls of cloth, stacked mattresses
        for j in range(3):
            m.beam("RD_render", (4.1 + 0.32 * k, y + 0.16 + 0.31 * j, -5.7), (4.1 + 0.32 * k, y + 0.16 + 0.31 * j, -4.5), 0.29, (OVERALL, WHITE, BLUE)[(k + j) % 3], 6, True)
    f.stop(3.95, 5.25, -5.75, -4.5, y, y + 1.0)
    for k in range(6):
        a, b = 0.05 * (k % 2), 0.06 * (k % 3)
        m.box("RD_render", 9.55 + a, y + 0.17 * k, -5.5 + b, 10.45 + a, y + 0.17 * k + 0.15, -3.6 + b, (tint(134, 128, 108), tint(96, 108, 122))[k % 2])
    f.stop(9.5, 10.55, -5.5, -3.5, y, y + 1.02)
    f.shelf(6.2, -5.8, 8.6, -5.4, y, "+z")
    f.litter(9.4, -1.6, y, "papers", 1.8, 1.4)
    f.mark(9.6, -1.6, y)
    # the tool crib
    f.table(5.4, 4.9, y, 1.6, 0.75, 0.76)
    clutter(f, 5.3, y + 0.77, 4.9, 12, 6, (0.6, 0.25))
    f.chair(5.5, 4.1, y, 0.2)
    f.shelf(4.0, 0.42, 7.9, 0.85, y, "+z", 2.0)
    cabinet(f, 10.4, 1.4, y, WEST, open_=2)
    cabinet(f, 10.4, 2.0, y, WEST)
    m.box("RD_render", 10.3, y, 3.2, 10.8, y + 1.9, 5.2, tint(104, 96, 70), "-y")    # lockers
    for k in range(4):
        m.box("RD_render", 10.27, y + 0.1, 3.24 + 0.5 * k, 10.3, y + 1.8, 3.66 + 0.5 * k, tint(84, 78, 56), "+x")
    f.stop(10.3, 10.8, 3.2, 5.2, y, y + 1.9)
    crates_in(f, 8.4, 2.6, y, 2)
    m.box("RD_render", 3.57, y + 1.1, 4.2, 3.6, y + 1.9, 5.4, tint(196, 190, 168), "-x")
    f.litter(6.6, 2.7, y, "papers", 1.8, 1.4)
    f.mark(6.4, 2.6, y)
    for u, v in ((-8, 1.5), (-8, -3.2), (-2, 1.5), (-2, -3.2), (7, -2.6), (7, 3.0)):
        strip_light(f, u, v, 4.0, 1.6)
        m.beam("RD_render", (u, 4.0, v), (u, 4.3, v), 0.03, DARK, 3)
    m.beam("RD_render", (-10.6, 3.7, -5.4), (3.3, 3.7, -5.4), 0.34, METAL, 6)    # extraction duct
    for u, v in ((-4.0, -3.4), (-1.3, -5.0)):
        m.beam("RD_render", (u, 3.7, -5.4), (u, 2.6, v), 0.2, METAL, 6)
    return f


# --- offices, power -----------------------------------------------------------------------------------

def cabin():
    """A site office of 8.4 by 3 m."""
    f = Yard()
    hut(f, 4.2, 1.5, 2.6, [("+v", -1.6, 1.15, 2.2)], [("+v", 1.0, 1.5, 1.0, 2.0, "dark"), ("+v", 3.0, 1.0, 1.0, 2.0, "curtain"), ("-v", 1.6, 1.5, 1.0, 2.0, "dark"), ("-v", -2.2, 1.2, 1.0, 2.0, "boards")],
        tint(150, 154, 142), "RD_sheet", inner=(0.72, 0.7, 0.62), t=0.12)
    m = f.m
    for u in (-4.2, 4.08):
        for v in (-1.5, 1.38):
            m.box("RD_render", u - 0.02, 0, v - 0.02, u + 0.14, 2.62, v + 0.14, DARK, "-y")
    m.sheet("RD_render", [(-2.18, 0.08, 1.5), (-2.75, 0.08, 2.4), (-2.75, 2.15, 2.4), (-2.18, 2.15, 1.5)], BLUE)    # the door
    m.box("RD_render", 3.0, 1.9, -1.9, 3.8, 2.5, -1.5, METAL, "+z")
    m.picture("vent", 3.4, 2.2, -1.91, 0.55, 0.5, "-z")
    m.box("RD_render", -2.1, 0, 1.52, -1.0, 0.055, 2.3, TIMBER, "-y")
    m.beam("RD_render", (4.0, 2.8, 0), (4.0, 4.4, 0), 0.05, DARK, 3)
    return f


def cabin_office():
    f, y = Furnish(), 0.06
    m = f.m
    for u, w, seed in ((1.6, 1.5, 31), (3.4, 1.3, 34)):
        f.table(u, -1.0, y, w, 0.7, 0.75)
        screen(f, u - 0.1, y + 0.75, -1.15, 0.2 if u < 2 else -0.3)
        clutter(f, u + 0.2, y + 0.76, -0.9, seed, 5, (0.35, 0.15))
    f.chair(1.6, -0.3, y, np.pi - 0.3)
    fallen_chair(f, 3.3, 0.1, y, 0.9)
    cabinet(f, 0.3, -1.05, y, open_=4)
    cabinet(f, -0.25, -1.05, y)
    f.table(3.55, 1.05, y, 0.9, 0.55, 0.8, WHITE)    # the kettle
    m.drum("RD_render", 3.4, 1.05, y + 0.8, y + 1.02, 0.09, METAL, 6)
    clutter(f, 3.7, y + 0.81, 1.05, 36, 3, (0.15, 0.1))
    f.shelf(-3.5, -1.36, -1.6, -1.0, y, "+z", 1.9)
    m.box("RD_render", -4.06, y + 1.0, -0.7, -4.02, y + 1.9, 0.9, tint(120, 96, 66))    # the duty board
    for k in range(5):
        m.picture(("poster_evac", "poster_missing", "poster_zone")[k % 3], -4.0, y + 1.5 - 0.1 * (k % 2), -0.5 + 0.3 * k, 0.24, 0.34, "+x")
    m.box("RD_render", -3.9, y, 0.7, -3.2, y + 0.35, 1.2, SAND, "-y")    # files packed to be burnt
    m.box("RD_render", -3.85, y + 0.35, 0.72, -3.3, y + 0.68, 1.15, STRAW, "-y")
    f.stop(-3.9, -3.2, 0.7, 1.2, y, y + 0.68)
    f.litter(0.4, 0.3, y, "papers", 2.2, 1.5)
    f.litter(-2.6, 0.0, y, "papers", 1.3, 1.0)
    f.mark(0.4, 0.3, y)
    f.mark(-2.4, 0.0, y)
    for u in (-2.0, 1.8):
        strip_light(f, u, 0.0, 2.58)
    return f


def cabin_bunks():
    """Where the last shift slept."""
    f, y = Furnish(), 0.06
    m = f.m
    for u in (3.55, 1.5):
        for h in (0.4, 1.3):
            m.box("RD_render", u - 0.4, y + h, -1.3, u + 0.4, y + h + 0.05, 0.62, METAL)
            m.box("RD_render", u - 0.37, y + h + 0.05, -1.26, u + 0.37, y + h + 0.17, 0.58, tint(134, 128, 108), "-y")
            m.box("RD_render", u - 0.25, y + h + 0.17, -1.2, u + 0.25, y + h + 0.26, -0.85, WHITE, "-y")
            m.box("RD_render", u - 0.385, y + h + 0.16, -0.5 + 0.3 * h, u + 0.385, y + h + 0.21, 0.6, OLIVE, "-y")
        for a in (-0.38, 0.38):
            for v in (-1.28, 0.6):
                m.post("RD_render", u + a, v, y, y + 1.75, 0.05, METAL)
        f.stop(u - 0.4, u + 0.4, -1.3, 0.62, y, y + 1.55)
    f.lockers(-3.95, -2.45, -1.36, y, tint(84, 96, 84))
    m.sheet("RD_render", [(-2.95, y + 0.1, -0.85), (-2.75, y + 0.1, -0.4), (-2.75, y + 1.8, -0.4), (-2.95, y + 1.8, -0.85)], tint(70, 82, 70))
    f.table(-0.6, -0.95, y, 1.3, 0.7, 0.75)
    clutter(f, -0.6, y + 0.76, -0.95, 41, 6, (0.5, 0.2))
    for k in range(7):    # a card game
        with m.at(-0.8 + 0.12 * (k % 4), y + 0.756 + 0.002 * k, -0.85 + 0.12 * (k // 4), 0.4 * k):
            m.quad("RD_render", [(-0.035, 0, 0.05), (0.035, 0, 0.05), (0.035, 0, -0.05), (-0.035, 0, -0.05)], (1.3, 1.28, 1.2))
    f.chair(-0.5, -0.25, y, np.pi + 0.4)
    f.chair(-1.65, -0.9, y, 1.4)
    m.box("RD_render", -3.9, y, 0.75, -3.0, y + 0.42, 1.25, OLIVE, "-y")
    m.box("RD_render", -3.85, y + 0.42, 0.8, -3.3, y + 0.6, 1.2, DARK, "-y")
    f.stop(-3.9, -3.0, 0.75, 1.25, y, y + 0.6)
    for u in (0.2, 0.5):    # boots
        m.box("RD_render", u - 0.06, y, 1.0, u + 0.06, y + 0.3, 1.28, RUBBER, "-y")
    m.picture("tag_help", -0.6, y + 1.7, -1.36, 1.6, 0.4)
    f.litter(-1.3, 0.35, y, "blood", 0.9, 1.1)
    for u, v in ((-1.6, 0.4), (0.5, 0.9), (-3.0, 0.1)):
        f.mark(u, v, y)
    for u in (-2.0, 1.8):
        strip_light(f, u, 0.0, 2.58)
    return f


def power():
    f = Yard()
    hut(f, 3.2, 2.6, 2.9, [("+v", 0.9, 1.7, 2.3)], [("+u", 0.0, 1.6, 1.3, 2.3, "vent"), ("-u", 0.0, 1.6, 1.3, 2.3, "vent"), ("-v", -1.0, 1.6, 1.3, 2.3, "vent")], tint(140, 138, 126), t=0.2)
    m = f.m
    m.picture("voltage", -1.6, 1.9, 2.62, 2.0, 0.28)
    m.beam("RD_render", (1.6, 3.0, -1.4), (1.6, 4.4, -1.4), 0.26, SOOT, 6)
    m.beam("RD_render", (1.6, 4.4, -1.4), (1.6, 4.7, -1.0), 0.26, SOOT, 6)
    m.sheet("RD_render", [(0.05, 0.06, 2.6), (-0.7, 0.06, 3.3), (-0.7, 2.25, 3.3), (0.05, 2.25, 2.6)], GREEN)
    m.beam("RD_render", (-2.9, 0.5, 2.68), (-2.9, 2.8, 2.68), 0.09, METAL, 4)
    return f


def power_in():
    f, y = Furnish(), 0.06
    m = f.m
    m.box("RD_render", -0.4, y, -2.2, 2.5, y + 0.12, -0.8, CONCRETE, "-y")    # the set on its plinth
    f.mesh("generator", 1.05, y + 0.12, -1.5, stop=False)
    f.stop(-0.4, 2.5, -2.2, -0.8, y, y + 1.6)
    m.beam("RD_render", (1.6, 1.5, -1.4), (1.6, 2.88, -1.4), 0.14, SOOT, 6)
    m.box("RD_render", -2.95, y, -1.9, -2.55, y + 1.9, 0.1, GREY, "-y")    # the switchboard
    for k in range(3):
        m.picture("panel", -2.54, y + 1.45, -1.55 + 0.68 * k, 0.6, 0.42, "+x")
        m.box("RD_render", -2.55, y + 0.15, -1.85 + 0.68 * k, -2.53, y + 1.1, -1.25 + 0.68 * k, [c * 0.8 for c in GREY], "-x")
    f.stop(-2.95, -2.55, -1.9, 0.1, y, y + 1.9)
    f.table(-1.9, 2.0, y, 1.8, 0.6, 0.85)
    clutter(f, -1.9, y + 0.86, 2.0, 51, 6, (0.7, 0.15))
    for k, (u, v) in enumerate(((2.6, 0.6), (2.6, 1.05), (2.15, 0.75))):    # fuel cans, carried in at the end
        m.box("RD_render", u - 0.17, y, v - 0.12, u + 0.17, y + 0.42, v + 0.12, RED if k else OLIVE, "-y")
        m.box("RD_render", u - 0.06, y + 0.42, v - 0.03, u + 0.06, y + 0.48, v + 0.03, DARK, "-y")
    f.stop(1.95, 2.78, 0.45, 1.2, y, y + 0.45)
    m.beam("RD_render", (-2.5, y + 0.03, -0.3), (-0.4, y + 0.03, -0.8), 0.06, RUBBER, 3)
    f.litter(-1.0, 0.5, y, "blood", 1.0, 1.2)
    m.quad("RD_render", [(0.1, y + 0.011, 0.1), (1.3, y + 0.011, 0.2), (1.5, y + 0.011, -0.75), (0.2, y + 0.011, -0.75)], BLACK)
    f.mark(-1.0, 0.5, y)
    f.mark(0.9, 0.6, y)
    strip_light(f, 0, 0.3, 2.88)
    return f


def tanks():
    """Fuel in its bund, water on legs, a transformer; the hose still out."""
    f = Yard()
    m = f.m
    for box in ((-7, 0, -3, -1, 0.7, -2.8), (-7, 0, 2.8, -1, 0.7, 3), (-7, 0, -2.8, -6.8, 0.7, 2.8), (-1.2, 0, -2.8, -1, 0.7, 2.8)):
        m.box("RD_render", *box, CONCRETE, "-y")
    m.beam("RD_render", (-6.2, 1.55, 0), (-1.8, 1.55, 0), 2.1, tint(170, 166, 150), 10, True)
    for u in (-5.2, -2.8):
        m.box("RD_render", u - 0.15, 0, -0.9, u + 0.15, 0.9, 0.9, CONCRETE, "-y")
    m.beam("RD_render", (-4, 2.5, 0), (-4, 3.1, 0), 0.4, DARK, 6, True)
    m.picture("danger", -4, 1.6, 1.08, 2.6, 0.36)
    f.stop(-7, -1, -3, 3, -0.3, 2.6)
    f.solid_box("RD_render", -0.9, 0, 1.6, -0.3, 1.5, 2.2, RED)    # the pump
    m.beam("RD_render", (-0.3, 1.0, 1.9), (0.8, 0.05, 2.6), 0.07, RUBBER, 3)
    m.beam("RD_render", (0.8, 0.05, 2.6), (2.4, 0.05, 3.4), 0.07, RUBBER, 3)
    for a in (-1.5, 1.5):    # the water tank
        for b in (-1.5, 1.5):
            p, q = 4.5 + a * 1.2, b * 1.2
            m.beam("RD_render", (p, 0, q), (4.5 + a, 5.2, b), 0.22, RUST, 4)
            f.stop(p - 0.15, p + 0.15, q - 0.15, q + 0.15, -0.3, 5.2)
        for y in (0.4, 2.8):
            m.beam("RD_render", (4.5 + a * 1.15, y, -1.7), (4.5 + a, y + 2.2, 1.6), 0.09, RUST, 3)
            m.beam("RD_render", (2.8, y, a * 1.15), (6.1, y + 2.2, a), 0.09, RUST, 3)
    m.drum("RD_sheet", 4.5, 0, 5.2, 8.2, 2.2, tint(120, 134, 130), 10, False)
    m.drum("RD_render", 4.5, 0, 8.2, 9.1, 2.3, RUST, 10, False, 0.0)
    m.drum("RD_render", 4.5, 0, 5.1, 5.2, 2.4, DARK, 10)
    m.quad("RD_render", [(2.9, 5.1, -1.6), (6.1, 5.1, -1.6), (6.1, 5.1, 1.6), (2.9, 5.1, 1.6)], DARK)
    m.drum("RD_render", 4.5, 0, 0, 5.2, 0.14, METAL, 6, False)
    m.picture("boil", 4.5, 6.6, 2.22, 2.6, 0.4)
    for s in (-0.2, 0.2):
        m.beam("RD_render", (6.9, 0, s), (6.75, 8.2, s), 0.05, METAL, 3)
    for y in np.arange(0.5, 8.0, 0.5):
        m.beam("RD_render", (6.88, y, -0.2), (6.88, y, 0.2), 0.04, METAL, 3)
    f.solid_box("RD_render", 9.0, 0, -1.0, 10.6, 1.9, 0.8, GREEN)
    for k in range(5):
        m.box("RD_render", 8.8, 0.3, -0.85 + 0.35 * k, 9.0, 1.6, -0.75 + 0.35 * k, GREEN, "+x")
    m.picture("voltage", 9.8, 1.2, 0.82, 1.4, 0.2)
    return f


# --- the garden, the graves ---------------------------------------------------------------------------

def plant(m, u, y, v, kind, size, rng):
    """A low-poly vegetable: a cabbage, a leafy bush or a dead stalk."""
    c = LEAF[int(rng.integers(3))]
    if kind == 0:
        m.drum("RD_render", u, v, y, y + 0.22 * size, 0.2 * size, c, 6, False, 0.05)
    elif kind == 1:
        for t in rng.uniform(0, 1) + np.arange(3) * 2.09:
            a, b = np.sin(t) * 0.26 * size, np.cos(t) * 0.26 * size
            m.sheet("RD_render", [(u, y, v), (u + a + b * 0.35, y + 0.35 * size, v + b - a * 0.35), (u + a, y + 0.62 * size, v + b), (u + a - b * 0.35, y + 0.35 * size, v + b + a * 0.35)], c)
    else:
        m.beam("RD_render", (u, y, v), (u + rng.uniform(-0.15, 0.15), y + 0.8 * size, v + rng.uniform(-0.15, 0.15)), 0.04, STRAW, 3)


def tunnel():
    """A 12 m polytunnel, its plastic torn: staging on both sides and beds down the middle."""
    f = Yard()
    m, rng, ribs = f.m, np.random.default_rng(61), np.linspace(-6, 6, 6)
    ring = [(3.0 * np.cos(t), 2.9 * np.sin(t)) for t in np.linspace(0, np.pi, 8)]
    torn = {(1, 2), (1, 3), (3, 4), (3, 5), (2, 3), (4, 1)}
    for j, v in enumerate(ribs):
        for k, (a, b) in enumerate(zip(ring, ring[1:])):
            m.beam("RD_render", (*a, v), (*b, v), 0.06, METAL, 3)
            if j < 5 and (j, k) not in torn:
                m.sheet("RD_render", [(*a, v + 2.4), (*a, v), (*b, v), (*b, v + 2.4)], tint(190, 196, 182))
    m.sheet("RD_render", [(*ring[2], -1.2), (*ring[2], -3.0), (0.6, 1.9, -2.6), (0.8, 1.7, -1.4)], tint(180, 186, 172))
    for v in (-6.0, 6.0):
        for s in (-1, 1):
            m.sheet("RD_render", [(s * 0.75, 0, v), (s * 3.0, 0, v), (s * 2.45, 1.75, v), (s * 0.75, 2.7, v)][::s], tint(180, 188, 170))
            m.post("RD_render", s * 0.72, v, 0, 2.75, 0.08, TIMBER)
            f.stop(min(s * 0.7, s * 3.0), max(s * 0.7, s * 3.0), v - 0.06, v + 0.06, -0.3, 2.2)
    for s in (-1, 1):
        f.stop(min(s * 2.8, s * 3.0), max(s * 2.8, s * 3.0), -6, 6, -0.3, 2.0)
        u0, u1 = sorted((s * 2.8, s * 1.9))
        for v0, v1 in ((-5.7, -0.5), (0.4, 5.7)):    # staging with pots
            m.box("RD_render", u0, 0.62, v0, u1, 0.7, v1, TIMBER)
            for v in (v0 + 0.2, (v0 + v1) / 2, v1 - 0.2):
                m.box("RD_render", u0 + 0.05, 0, v - 0.04, u1 - 0.05, 0.62, v + 0.04, TIMBER, "-y +y")
            f.stop(u0, u1, v0, v1, -0.3, 0.7)
            for v in np.arange(v0 + 0.35, v1, 0.62):
                if rng.random() < 0.85:
                    u = s * 2.35 + rng.uniform(-0.2, 0.2)
                    m.drum("RD_render", u, v, 0.7, 0.92, 0.1, tint(150, 82, 54), 6, True, 0.14)
                    plant(m, u, 0.92, v, int(rng.integers(1, 3)), rng.uniform(0.7, 1.1), rng)
    for v0, v1 in ((-4.6, -0.6), (0.8, 4.4)):
        f.solid_box("RD_render", -0.6, 0, v0, 0.6, 0.45, v1, TIMBER, "-y +y")
        m.quad("RD_render", [(-0.6, 0.43, v1), (0.6, 0.43, v1), (0.6, 0.43, v0), (-0.6, 0.43, v0)], SOIL)
        for v in np.arange(v0 + 0.3, v1, 0.55):
            for u in (-0.3, 0.3):
                plant(m, u, 0.43, v, 1 if v < 0 else int(rng.integers(0, 3)), rng.uniform(0.8, 1.5), rng)
    m.drum("RD_render", 2.3, 0.0, 0, 0.35, 0.18, GREEN, 6)
    m.beam("RD_render", (-1.2, 0.03, -5), (-1.4, 0.03, 4.5), 0.06, GREEN, 3)
    return f


def bed_plot():
    """A raised bed, 1.8 by 7 m, half dug over."""
    f = Yard()
    m, rng = f.m, np.random.default_rng(62)
    f.solid_box("RD_render", -0.9, 0, -3.5, 0.9, 0.44, 3.5, TIMBER, "-y +y")
    m.quad("RD_render", [(-0.88, 0.42, 3.48), (0.88, 0.42, 3.48), (0.88, 0.42, -3.48), (-0.88, 0.42, -3.48)], SOIL)
    for v in np.arange(-3.1, 3.3, 0.62):
        for u in (-0.5, 0.05, 0.55):
            if rng.random() < 0.78:
                plant(m, u, 0.42, v + rng.uniform(-0.1, 0.1), 0 if v > 0.8 else int(rng.integers(1, 3)), rng.uniform(0.8, 1.4), rng)
    for v in (-3.0, -1.4):    # bean poles
        for s in (-1, 1):
            m.beam("RD_render", (s * 0.6, 0.4, v), (0, 2.1, v), 0.04, TIMBER, 3)
    m.beam("RD_render", (0, 2.1, -3.2), (0, 2.1, -1.2), 0.04, TIMBER, 3)
    m.beam("RD_render", (1.05, 0, 1.0), (0.92, 1.4, 1.2), 0.045, TIMBER, 3)    # a spade left against it
    m.box("RD_render", 0.98, 0.0, 0.88, 1.06, 0.3, 1.1, METAL, "-y")
    return f


def graves():
    """The prison's own burial ground: old stones in rows, then stick crosses, then one trench. Front +v."""
    f = Yard()
    m, rng, bark = f.m, np.random.default_rng(63), tint(86, 74, 60)
    for a, b in (((-8, -6), (8, -6)), ((-8, -6), (-8, 6)), ((8, -6), (8, 6)), ((-8, 6), (-1.2, 6)), ((1.2, 6), (8, 6))):
        n = int(max(abs(a[0] - b[0]), abs(a[1] - b[1])) / 1.6)
        for k in range(n + 1):
            m.post("RD_render", *(np.array(a) + (np.array(b) - a) * k / n), 0, 1.0, 0.09, tint(150, 146, 132))
        for y in (0.45, 0.85):
            m.beam("RD_render", (a[0], y, a[1]), (b[0], y, b[1]), 0.07, tint(150, 146, 132), 4)
        f.stop(min(a[0], b[0]) - 0.05, max(a[0], b[0]) + 0.05, min(a[1], b[1]) - 0.05, max(a[1], b[1]) + 0.05, -0.3, 1.0)
    for k in range(10):    # stones
        u, v = -6.6 + 1.7 * (k % 5), -4.6 + 2.6 * (k // 5)
        with m.at(u, 0, v, rng.uniform(-0.15, 0.15)):
            h = rng.uniform(0.6, 0.85)
            m.box("RD_render", -0.27, 0, -0.07, 0.27, h, 0.07, CONCRETE, "-y")
            m.box("RD_render", -0.17, h, -0.07, 0.17, h + 0.12, 0.07, CONCRETE, "-y")
            m.quad("RD_render", [(-0.35, 0.02, 1.7), (0.35, 0.02, 1.7), (0.35, 0.03, 0.15), (-0.35, 0.03, 0.15)], SOIL)
        f.stop(u - 0.27, u + 0.27, v - 0.08, v + 0.08, -0.3, 0.7)
    for u in (-6.4, -4.85, -3.3, -1.75, 1.35, 2.9, 4.45):    # the new ones
        v = 2.2 + rng.uniform(-0.2, 0.2)
        with m.at(u, 0, v, rng.uniform(-0.12, 0.12)):
            m.drum("RD_render", 0, 0.9, 0, 0.32, 0.75, SOIL, 6, False, 0.12)
            m.beam("RD_render", (0, 0, 0), (rng.uniform(-0.1, 0.1), 1.05, 0), 0.07, STRAW, 4)
            m.beam("RD_render", (-0.28, 0.78, 0.02), (0.28, 0.78, 0.02), 0.07, STRAW, 4)
        f.mark(u, v + 0.8, 0.0, 0.6)
    m.quad("RD_render", [(3.0, 0.045, -0.6), (6.9, 0.045, -0.4), (7.0, 0.045, -2.5), (3.1, 0.045, -2.7)], (0.06, 0.05, 0.04))    # the trench, sheeted
    for k in range(3):
        bag(m, 3.8 + 1.1 * k, -1.55, 0.06 * (k - 1), WHITE if k == 1 else BLACK)
    f.stop(3.3, 6.6, -2.5, -0.6, -0.3, 0.45)
    for k in range(4):    # the spoil heap and its spades
        m.drum("RD_render", 3.4 + 1.1 * k, -4.2 + 0.2 * (k % 2), 0, 0.75 + 0.15 * (k % 2), 0.95, SOIL, 6, False, 0.15)
    f.stop(2.9, 7.4, -4.9, -3.5, -0.3, 0.7)
    for u in (4.2, 5.6):
        m.beam("RD_render", (u, 0.5, -3.9), (u + 0.25, 1.7, -3.7), 0.05, TIMBER, 3)
    m.drum("RD_render", -6.2, 4.6, 0, 2.6, 0.26, bark, 6, False, 0.17)    # a dead tree, a bench under it
    for p, q in (((-6.2, 2.5, 4.6), (-5.0, 4.6, 4.2)), ((-6.2, 2.4, 4.6), (-7.3, 4.2, 5.2)), ((-6.2, 2.5, 4.6), (-6.3, 5.0, 3.8)), ((-5.6, 3.55, 4.4), (-4.4, 4.4, 5.0)), ((-6.7, 3.2, 4.9), (-7.0, 4.6, 4.0))):
        m.beam("RD_render", p, q, 0.13, bark, 4)
    f.stop(-6.45, -5.95, 4.35, 4.85, -0.3, 2.6)
    f.bench(-3.6, 5.0, 0.0, 1.8)
    return f


# --- vehicles and heavy things ----------------------------------------------------------------------

def car(colour, burnt=False, doors=False):
    f = Yard()
    f.solid += sedan(f.m, colour, burnt, doors)
    if burnt:
        f.m.quad("RD_render", [(-1.9, 0.052, 2.9), (1.7, 0.052, 2.7), (2.0, 0.052, -2.8), (-1.6, 0.052, -3.0)], BLACK)
    return f


def hollow(m, w, y0, y1, v0, v1, colour):
    """The inside of a lorry's box, open at `v0`: floor, sides and the far end."""
    m.quad("RD_render", [(-w, y0, v1), (w, y0, v1), (w, y0, v0), (-w, y0, v0)], colour)
    m.quad("RD_render", [(-w, y0, v1), (-w, y0, v0), (-w, y1, v0), (-w, y1, v1)], colour)
    m.quad("RD_render", [(w, y0, v0), (w, y0, v1), (w, y1, v1), (w, y1, v0)], colour)
    m.quad("RD_render", [(w, y0, v1), (-w, y0, v1), (-w, y1, v1), (w, y1, v1)], colour)


def prison_van():
    """A 6 m cell van, its back doors burst open."""
    f = Yard()
    m, body = f.m, tint(128, 132, 128)
    m.box("RD_render", -1.05, 0.5, -3.0, 1.05, 2.75, 1.3, body, "-z -y")
    hollow(m, 1.0, 0.56, 2.7, -3.0, -0.4, (0.3, 0.3, 0.28))
    for s, face in ((1, "+x"), (-1, "-x")):
        m.box("RD_render", s * 1.0, 0.95, -2.8, s * 0.62, 1.0, -0.5, METAL)    # the benches inside
        m.sheet("RD_render", [(s * 1.05, 0.55, -3.0), (s * 1.75, 0.55, -3.6), (s * 1.75, 2.7, -3.6), (s * 1.05, 2.7, -3.0)][::s], body)
        m.box("RD_render", s * 1.05, 1.1, -3.0, s * 1.07, 1.35, 1.3, BLUE, "-z +z")
        for v in (-2.2, -1.2, -0.2):
            m.picture("dark", s * 1.06, 2.15, v, 0.5, 0.32, face)
            m.box("RD_render", s * 1.06, 2.12, v - 0.25, s * 1.08, 2.16, v + 0.25, METAL)
        c = [(s * 0.99, 1.45, 3.1), (s * 0.99, 1.45, 1.3), (s * 0.95, 2.45, 1.3), (s * 0.9, 2.35, 2.2)]
        m.quad("RD_render", c if s > 0 else c[::-1], body)
        m.picture("dark", s * 1.0, 1.85, 1.95, 0.8, 0.6, face)
        m.box("RD_render", s * 0.7 - 0.18, 0.85, 3.1, s * 0.7 + 0.18, 1.05, 3.14, LAMP, "-z")
    m.box("RD_render", -0.99, 0.5, 1.3, 0.99, 1.45, 3.1, body, "-y -z")
    m.quad("RD_render", [(-0.99, 1.45, 3.1), (0.99, 1.45, 3.1), (0.9, 2.35, 2.2), (-0.9, 2.35, 2.2)], GLASS)
    m.quad("RD_render", [(-0.9, 2.35, 2.2), (0.9, 2.35, 2.2), (0.95, 2.45, 1.3), (-0.95, 2.45, 1.3)], body)
    m.box("RD_render", -1.02, 0.42, 3.05, 1.02, 0.68, 3.22, DARK)
    m.picture("prison", 0.0, 2.6, 1.31, 1.8, 0.24)
    wheels(m, 1.05, (-2.0, 2.2), 0.4)
    m.picture("blood", 0.2, 0.05, -4.2, 1.3, 1.8, "+y")
    f.stop(-1.05, 1.05, -3.0, 3.2, -0.3, 2.6)
    return f


def dock():
    """The loading platform on the cell house's back wall (v 0) and the lorry that backed up to it. Front +v."""
    f = Yard()
    m = f.m
    f.solid_box("RD_render", -6.0, 0, 0.05, 6.0, 1.2, 4.0, CONCRETE)
    m.box("RD_render", -6.0, 1.0, 4.0, 6.0, 1.2, 4.06, YELLOW, "-z")
    for u in (-4.6, -3.4, -0.9, 0.9, 3.4, 4.6):    # rubber bumpers
        m.box("RD_render", u - 0.15, 0.45, 4.0, u + 0.15, 1.0, 4.16, RUBBER, "-z")
    for s in (-1, 1):
        for k in range(3):    # steps up each end
            u0, u1 = sorted((s * (6.0 + 0.35 * (2 - k)), s * (6.35 + 0.35 * (2 - k))))
            f.solid_box("RD_render", u0, 0, 0.3, u1, 0.3 * (k + 1), 1.7, CONCRETE)
        m.beam("RD_render", (s * 7.05, 1.1, 1.8), (s * 6.0, 2.1, 1.8), 0.05, METAL, 4)
        for u, y in ((7.0, 1.1), (6.05, 2.1)):
            m.post("RD_render", s * u, 1.8, 0.0, y, 0.05, METAL)
        m.beam("RD_render", (s * 5.8, 1.2, 0.1), (s * 5.8, 4.6, 0.1), 0.16, RUST, 4)
        m.beam("RD_render", (s * 5.8, 3.2, 0.1), (s * 5.8, 4.4, 3.6), 0.12, RUST, 3)
    m.sheet("RD_sheet", [(-6.4, 4.4, 4.6), (6.4, 4.4, 4.6), (6.4, 4.9, 0.05), (-6.4, 4.9, 0.05)], RUST)
    for u, cell in ((-3.2, "shutter"), (0.6, "shutter_tag")):
        m.box("RD_render", u - 1.5, 1.2, 0.02, u + 1.5, 4.0, 0.1, GREY, "-z -y")
        m.picture(cell, u, 2.5, 0.11, 2.6, 2.6)
    m.picture("door_steel", 4.2, 2.25, 0.09, 1.0, 2.1)
    m.picture("mess", -1.3, 4.25, 0.12, 3.6, 0.4)
    for k, (u, v, n) in enumerate(((-4.8, 1.2, 4), (-2.6, 1.0, 2), (3.0, 1.1, 3))):    # what they were unloading
        with m.at(u, 1.2, v):
            m.box("RD_render", -0.6, 0, -0.55, 0.6, 0.14, 0.55, TIMBER, "-y")
            for j in range(n):
                a, y = -0.52 + 0.55 * (j % 2), 0.14 + 0.5 * (j // 2)
                m.box("RD_render", a, y, -0.45, a + 0.5, y + 0.48, 0.4, (STRAW, SAND, tint(120, 134, 110))[(j + k) % 3], "-y")
        f.stop(u - 0.6, u + 0.6, v - 0.55, v + 0.55, 1.2, 1.4 + 0.5 * ((n + 1) // 2))
    m.beam("RD_render", (1.6, 1.25, 2.6), (2.0, 2.4, 2.3), 0.05, RED, 4)    # a hand truck
    m.box("RD_render", 1.4, 1.2, 2.6, 2.0, 1.25, 3.0, RED)
    with m.at(-0.3, 0, 9.0, 0.03):    # the lorry: its box ends 0.5 m from the platform
        m.box("RD_render", -1.25, 0.95, -4.5, 1.25, 1.1, 2.6, DARK)
        m.box("RD_sheet", -1.25, 1.1, -4.5, 1.25, 3.7, 2.4, tint(176, 172, 156), "-z -y")
        hollow(m, 1.2, 1.14, 3.65, -4.5, -1.5, (0.32, 0.31, 0.29))
        for k in range(5):
            a, y = -1.0 + 0.7 * (k % 3), 1.14 + 0.5 * (k // 3)
            m.box("RD_render", a, y, -3.0, a + 0.6, y + 0.48, -2.2, STRAW, "-y")
        m.box("RD_render", -1.15, 0.7, 2.7, 1.15, 1.9, 4.7, RED, "-y")
        m.quad("RD_render", [(-1.15, 1.9, 4.7), (1.15, 1.9, 4.7), (1.05, 2.8, 4.2), (-1.05, 2.8, 4.2)], GLASS)
        m.box("RD_render", -1.05, 2.8, 2.7, 1.05, 2.9, 4.2, RED, "-y")
        for s, face in ((1, "+x"), (-1, "-x")):
            c = [(s * 1.15, 1.9, 4.7), (s * 1.15, 1.9, 2.7), (s * 1.05, 2.8, 2.7), (s * 1.05, 2.8, 4.2)]
            m.quad("RD_render", c if s > 0 else c[::-1], RED)
            m.picture("dark", s * 1.125, 2.32, 3.55, 1.0, 0.6, face)
            m.box("RD_render", s * 0.75 - 0.2, 1.0, 4.7, s * 0.75 + 0.2, 1.22, 4.74, LAMP, "-z")
            m.picture("grocer", s * 1.27, 2.7, -1.0, 5.0, 0.62, face)
        m.box("RD_render", -1.2, 0.5, 4.65, 1.2, 0.82, 4.85, DARK)
        wheels(m, 1.22, (-3.2, -2.1, 3.6), 0.5, 0.32)
    f.stop(-1.75, 1.15, 4.45, 13.9, -0.3, 3.7)
    return f


def box_shut():
    f = Yard()
    container(f.m, 0, 0, 0, tint(120, 62, 46))
    f.stop(-1.2, 1.2, -3, 3, -0.3, 2.55)
    return f


def box_open():
    """A looted container: solid, since its back is stacked full."""
    f = Yard()
    container(f.m, 0, 0, 0, BLUE, open_=True)
    f.stop(-1.2, 1.2, -3, 3, -0.3, 2.55)
    f.stop(*crates(f.m, -0.6, 3.5, 2, TIMBER, 4))
    f.m.picture("papers", 1.4, 0.05, 4.6, 2.0, 1.5, "+y")
    return f


def kennels():
    """Five runs under a lean-to roof, all doors open: somebody let the dogs out. Front +v."""
    f = Yard()
    m, w, wall = f.m, 1.9, tint(140, 138, 126)
    m.quad("RD_render", [(-4.85, 0.044, 2.4), (4.85, 0.044, 2.4), (4.85, 0.044, -2.5), (-4.85, 0.044, -2.5)], (0.75, 0.74, 0.7))
    f.solid_box("RD_render", -4.85, 0, -2.6, 4.85, 2.3, -2.4, wall)
    for k in range(6):
        u = -4.75 + w * k
        m.box("RD_render", u - 0.06, 0, -2.4, u + 0.06, 1.0, 2.2, wall, "-y -z")
        f.stop(u - 0.06, u + 0.06, -2.4, 2.2, -0.3, 2.0)
        m.both("fence", u, 1.5, -0.1, 4.6, 1.0, "z")
        m.post("RD_render", u, 2.2, 0, 2.3, 0.08, METAL)
    for k in range(5):
        u = -4.75 + w * k
        m.both("fence", u + 0.36, 1.0, 2.2, 0.6, 2.0)    # beside each door, and the door swung out
        m.post("RD_render", u + 0.68, 2.2, 0, 2.05, 0.06, METAL)
        f.stop(u, u + 0.7, 2.16, 2.24, -0.3, 2.0)
        with m.at(u + 0.72, 0, 2.2, (-1.9, -2.3, -1.6, -2.5, -1.8)[k]):
            m.both("fence", 0.5, 1.0, 0, 1.0, 1.9)
            for y in (0.06, 1.95):
                m.beam("RD_render", (0, y, 0), (1.0, y, 0), 0.05, METAL, 3)
        with m.at(u + 0.85, 0, -1.75):    # a plank box and a bowl
            m.box("RD_render", -0.5, 0, -0.6, 0.5, 0.75, 0.35, TIMBER, "-y -z")
            m.quad("RD_render", [(-0.22, 0.02, 0.36), (0.22, 0.02, 0.36), (0.22, 0.55, 0.36), (-0.22, 0.55, 0.36)], (0.03, 0.03, 0.03))
            m.sheet("RD_render", [(-0.6, 0.74, 0.5), (0.6, 0.74, 0.5), (0.6, 0.95, -0.65), (-0.6, 0.95, -0.65)], RUST)
        f.stop(u + 0.3, u + 1.4, -2.4, -1.4, -0.3, 0.85)
        m.drum("RD_render", u + 1.45, 1.5, 0.044, 0.14, 0.15, METAL, 6)
    m.sheet("RD_sheet", [(-5.1, 2.35, 1.0), (3.0, 2.35, 1.0), (3.0, 2.75, -2.8), (-5.1, 2.75, -2.8)], GREEN)
    m.sheet("RD_sheet", [(3.1, 1.3, 1.2), (5.1, 2.0, 1.0), (5.1, 2.7, -2.8), (3.1, 2.7, -2.8)], RUST)
    m.picture("blood", 0.2, 0.06, 0.4, 0.9, 1.5, "+y")
    m.beam("RD_render", (-4.75, 2.2, 2.2), (4.75, 2.2, 2.2), 0.06, METAL, 4)
    return f


def seg_pens():
    """Three roofed cages for one man each: an hour a day. Front +v."""
    f = Yard()
    m, w, d, h = f.m, 3.8, 3.6, 3.0
    m.quad("RD_render", [(-1.5 * w, 0.044, d), (1.5 * w, 0.044, d), (1.5 * w, 0.044, -d), (-1.5 * w, 0.044, -d)], (0.72, 0.71, 0.68))
    f.mesh_wall((-1.5 * w, -d), (1.5 * w, -d), h, False, w)
    for k in range(4):
        f.mesh_wall((w * (k - 1.5), -d), (w * (k - 1.5), d), h, False, d)
    for k in range(3):
        c = w * (k - 1)
        f.mesh_wall((c - w / 2, d), (c - 0.6, d), h, False, 9)
        f.mesh_wall((c + 0.6, d), (c + w / 2, d), h, False, 9)
        m.beam("RD_render", (c - 0.6, 2.3, d), (c + 0.6, 2.3, d), 0.07, METAL, 4)
        with m.at(c - 0.6, 0, d, (-1.5, -0.9, -2.2)[k]):
            m.both("fence", 0.58, 1.12, 0, 1.15, 2.2)
            m.beam("RD_render", (0, 1.1, 0), (1.15, 1.1, 0), 0.09, DARK, 4)
        roof = [(c - w / 2, h, d), (c + w / 2, h, d), (c + w / 2, h, -d), (c - w / 2, h, -d)]
        m.cell("fence", roof)
        m.cell("fence", roof[::-1])
        f.solid_box("RD_render", c - 1.7, 0, -3.35, c + (0.1 if k == 1 else 1.7), 0.45, -2.95, CONCRETE)
        m.beam("RD_render", (c - w / 2, 2.25, -1.4), (c + w / 2, 2.25, -1.4), 0.06, METAL, 6)
    m.box("RD_render", -2.75, 3.08, d - 0.05, 2.75, 3.72, d + 0.01, DARK, "+z")
    m.picture("segregation", 0, 3.4, d + 0.02, 5.4, 0.62)
    m.sheet("RD_render", [(-0.4, 0.07, 0.4), (0.5, 0.12, 0.5), (0.4, 0.06, -0.4), (-0.3, 0.06, -0.2)], OVERALL)
    m.picture("blood", 3.6, 0.06, 1.2, 1.4, 1.7, "+y")
    for u, v in ((-3.6, 0.6), (0.1, 0.2), (3.8, -0.8)):
        f.mark(u, v, 0.044)
    return f


def laundry_line():
    """Two T-posts and three lines, 8 m: sheets and orange uniforms, some down."""
    f = Yard()
    m, rng = f.m, np.random.default_rng(64)
    for u in (-4.0, 4.0):
        m.post("RD_render", u, 0, 0, 2.2, 0.12, METAL)
        m.beam("RD_render", (u, 2.15, -0.9), (u, 2.15, 0.9), 0.08, METAL, 4)
        f.stop(u - 0.1, u + 0.1, -0.1, 0.1, -0.3, 2.2)
    for j, v in enumerate((-0.8, 0.0, 0.8)):
        m.beam("RD_render", (-4, 2.13, v), (4, 2.13, v), 0.02, DARK, 3)
        u = -3.7 + rng.uniform(0, 0.4)
        while u < 2.6:
            w, h = (1.3, 1.5) if (j + int(u * 7)) % 2 else (0.55, 0.95)
            if rng.random() < 0.72:
                c = tint(196, 190, 170) if w > 1 else (tint(190, 98, 40), tint(96, 108, 122))[rng.integers(2)]
                s = rng.uniform(-0.18, 0.18)
                m.sheet("RD_render", [(u, 2.1 - h, v + s), (u + w, 2.14 - h, v + s * 0.6), (u + w, 2.12, v), (u, 2.12, v)], c)
                if w < 1:    # a sleeve
                    m.sheet("RD_render", [(u - 0.18, 1.6, v + s * 0.5), (u, 1.75, v + s * 0.4), (u, 2.1, v), (u - 0.1, 2.0, v)], c)
            u += w + rng.uniform(0.1, 0.5)
    m.sheet("RD_render", [(-1.0, 0.04, 1.6), (0.3, 0.06, 1.8), (0.5, 0.05, 0.9), (-0.7, 0.12, 0.8)], tint(180, 174, 154))
    m.box("RD_render", 2.4, 0, 1.1, 3.1, 0.4, 1.6, STRAW, "-y")
    f.mark(0, 1.2, 0.0, 0.6)
    f.mark(2.7, 1.3, 0.0)
    return f


def refuse():
    """A full skip, two wheeled bins and burst bags."""
    f = Yard()
    m, rng = f.m, np.random.default_rng(65)
    prof = [(-1.5, 0.15), (1.5, 0.15), (2.1, 1.35), (-2.1, 1.35)]
    for s in (1, -1):
        c = [(a, y, s * 0.95) for a, y in prof]
        m.sheet("RD_render", c if s > 0 else [c[1], c[0], c[3], c[2]], YELLOW)
        m.beam("RD_render", (-2.1, 1.35, s * 0.95), (2.1, 1.35, s * 0.95), 0.1, YELLOW, 4)
        e = [(s * 1.5, 0.15, 0.95), (s * 1.5, 0.15, -0.95), (s * 2.1, 1.35, -0.95), (s * 2.1, 1.35, 0.95)]
        m.sheet("RD_render", e if s > 0 else [e[1], e[0], e[3], e[2]], YELLOW)
    m.quad("RD_render", [(-1.9, 1.0, 0.93), (1.9, 1.0, 0.93), (1.9, 1.0, -0.93), (-1.9, 1.0, -0.93)], (0.1, 0.1, 0.1))
    for k in range(9):
        m.drum("RD_render", rng.uniform(-1.4, 1.4), rng.uniform(-0.55, 0.55), 0.95, 1.35 + rng.uniform(0, 0.35), 0.38, (BLACK, BLACK, tint(120, 124, 110))[k % 3], 6, True, 0.1)
    m.beam("RD_render", (-0.4, 1.1, -0.2), (1.2, 2.2, 0.5), 0.09, TIMBER, 4)
    f.stop(-2.1, 2.1, -1.0, 1.0, -0.3, 1.4)
    for k, u in enumerate((2.75, 3.5)):
        with m.at(u, 0, -0.3 + 0.2 * k, 0.15 * k):
            m.box("RD_render", -0.3, 0.1, -0.35, 0.3, 1.0, 0.35, GREEN, "-y")
            m.box("RD_render", -0.33, 1.0, -0.38, 0.33, 1.07, 0.38, DARK)
    f.stop(2.4, 3.9, -0.7, 0.4, -0.3, 1.05)
    for _ in range(6):
        u, v = rng.uniform(-2.6, 3.4), rng.uniform(1.3, 2.0)
        m.drum("RD_render", u, v, 0, 0.42, 0.34, (0.07, 0.07, 0.075), 6, True, 0.1)
        f.mark(u, v, 0.0)
    m.picture("papers", 0.4, 0.05, 2.4, 3.0, 2.2, "+y")
    return f


# --- the outbreak -------------------------------------------------------------------------------------

def tent_walls(f, v, w, d):
    """Colliders of a `tent` at (0, v): open in front."""
    for b in ((-w - 0.1, -w + 0.1, v - d, v + d, -0.3, 1.2), (w - 0.1, w + 0.1, v - d, v + d, -0.3, 1.2), (-w, w, v - d - 0.1, v - d + 0.1, -0.3, 1.6)):
        f.stop(*b)


def med_tent():
    """A field ward one can walk into: two beds, a table, a drip."""
    f = Yard()
    m, w, d = f.m, 2.4, 3.1
    tent(m, 0, 0, 0, tint(142, 144, 122), True, (w, d), 2.7)
    tent_walls(f, 0, w, d)
    m.quad("RD_render", [(-w + 0.1, 0.044, d), (w - 0.1, 0.044, d), (w - 0.1, 0.044, -d + 0.1), (-w + 0.1, 0.044, -d + 0.1)], tint(96, 98, 84))
    for s in (-1, 1):
        cot(m, s * 1.85, 0, -1.7, blanket=WHITE if s < 0 else None)
        f.stop(s * 1.85 - 0.4, s * 1.85 + 0.4, -2.7, -0.7, -0.3, 0.48)
    m.post("RD_render", 1.1, -2.5, 0, 1.8, 0.04, METAL)
    m.box("RD_render", 1.02, 1.45, -2.53, 1.18, 1.75, -2.47, (0.85, 0.85, 0.72))
    f.table(0, -2.65, 0.0, 1.0, 0.5, 0.75, WHITE)
    clutter(f, 0, 0.76, -2.65, 71, 5, (0.35, 0.12))
    m.picture("blood", 0.3, 0.055, -0.4, 1.3, 1.7, "+y")
    return f


def cots():
    """Eight field beds in two rows, abandoned: blankets, drips, one bed on its side."""
    f = Yard()
    m, rng = f.m, np.random.default_rng(72)
    for k in range(8):
        u, v = -2.85 + 1.9 * (k % 4), -1.75 + 3.4 * (k // 4)
        if k == 6:    # over on its side
            with m.at(u, 0, v, 0.5):
                m.sheet("RD_render", [(-0.02, 0.02, -0.95), (-0.02, 0.02, 0.95), (-0.12, 0.72, 0.95), (-0.12, 0.72, -0.95)], CANVAS)
                for q in (-0.7, 0.7):
                    m.beam("RD_render", (0, 0.05, q), (0.5, 0.6, q), 0.04, DARK, 3)
                    m.beam("RD_render", (-0.1, 0.7, q), (0.5, 0.1, q), 0.04, DARK, 3)
            f.stop(u - 0.5, u + 0.6, v - 0.95, v + 0.95, -0.3, 0.72)
            continue
        cot(m, u, 0, v, rng.uniform(-0.08, 0.08), blanket=(None, WHITE, tint(104, 112, 120), OLIVE)[int(rng.integers(4))])
        f.stop(u - 0.4, u + 0.4, v - 1.0, v + 1.0, -0.3, 0.46)
    for u, v in ((-1.9, -2.4), (1.95, -0.4)):
        m.post("RD_render", u, v, 0, 1.8, 0.04, METAL)
        m.box("RD_render", u - 0.08, 1.45, v - 0.03, u + 0.08, 1.75, v + 0.03, (0.85, 0.85, 0.72))
        f.mark(u, v, 0.0)
    m.picture("blood", 1.9, 0.055, -1.9, 0.9, 1.4, "+y")
    m.picture("papers", -1.2, 0.057, 0.0, 2.0, 1.2, "+y")
    return f


def barricade():
    """Half of the burnt barricade before the cell house: bunks, a table, charred timber."""
    f = Yard()
    m, rng = f.m, np.random.default_rng(73)
    m.quad("RD_render", [(-3.6, 0.052, 1.7), (3.4, 0.052, 1.9), (3.7, 0.052, -1.8), (-3.4, 0.052, -1.6)], BLACK)
    for k in range(3):    # bunk frames on end
        tone = RUST if k == 1 else SOOT
        with m.at(-2.0 + 2.1 * k, 0, 0.1 * (k % 2), 0.2 - 0.25 * k):
            for a in (-0.9, 0.9):
                m.beam("RD_render", (a, 0, 0.5), (a * 0.95, 1.5, -0.25), 0.07, tone, 4)
            for h in (0.3, 0.7, 1.1, 1.45):
                m.beam("RD_render", (-0.9, h, 0.5 - h * 0.5), (0.9, h, 0.5 - h * 0.5), 0.05, tone, 3)
            m.sheet("RD_render", [(-0.7, 0.1, 0.42), (0.75, 0.05, 0.45), (0.6, 1.0, -0.02), (-0.65, 1.15, -0.1)], tint(92, 86, 72) if k == 0 else SOOT)
    for k in range(9):
        a, b = rng.uniform(-2.6, 2.4), rng.uniform(-0.8, 0.8)
        m.beam("RD_render", (a, rng.uniform(0.05, 0.3), b), (a + rng.uniform(-0.7, 0.7), rng.uniform(0.6, 1.5), -b * 0.6), rng.uniform(0.08, 0.15), SOOT if k % 3 else tint(96, 78, 60), 4)
    with m.at(1.0, 0, -0.75, 0.1):    # a table on its side
        m.box("RD_render", -0.9, 0, -0.05, 0.9, 0.85, 0.0, tint(110, 104, 92), "-y")
        for a in (-0.8, 0.8):
            for y in (0.1, 0.75):
                m.beam("RD_render", (a, y, 0), (a, y, -0.6), 0.06, METAL, 3)
    m.drum("RD_render", -2.9, 0.4, 0, 0.9, 0.3, SOOT, 8)
    m.drum("RD_render", 3.0, 0.3, 0, 0.9, 0.3, RUST, 8)
    f.stop(-3.2, 3.3, -0.85, 0.75, -0.3, 1.35)
    m.both("wire", 0.3, 1.5, 0.3, 6.0, 0.7)
    return f


def queue():
    """Four crowd barriers in a line, 8.8 m, one pushed over."""
    f = Yard()
    m = f.m
    for k in range(4):
        u, down = -3.3 + 2.2 * k, k == 2
        at = (lambda y: (0.05 + 0.02 * y, 0.95 * y - 0.3)) if down else (lambda y: (y, 0.0))
        (h0, v0), (h1, v1) = at(0.2), at(1.08)
        with m.at(u, 0, 0, 0.06 * (-1) ** k):
            for h, v in ((h0, v0), (h1, v1)):
                m.beam("RD_render", (-1.05, h, v), (1.05, h, v), 0.05, METAL, 4)
            for a in np.arange(-1.05, 1.06, 0.3):
                m.beam("RD_render", (a, h0, v0), (a, h1, v1), 0.03, METAL, 3)
            for a in (-0.8, 0.8) if not down else ():
                m.beam("RD_render", (a, 0.03, -0.3), (a, 0.03, 0.3), 0.06, METAL, 3)
                m.beam("RD_render", (a, 0.03, 0), (a, 0.2, 0), 0.05, METAL, 3)
        if down:
            f.mark(u, 0.3, 0.0, 0.5)
        else:
            f.stop(u - 1.05, u + 1.05, -0.12, 0.12, -0.3, 1.1)
    return f


def gym():
    """The weight pile, pull-up bars and dip bars; carries the exercise yard's Space."""
    f = Yard()
    m = f.m
    m.quad("RD_render", [(-4.6, 0.044, 3.2), (4.6, 0.044, 3.2), (4.6, 0.044, -3.2), (-4.6, 0.044, -3.2)], (0.5, 0.49, 0.47))

    def plate(u, y, v, r, w=0.06):
        m.beam("RD_render", (u - w / 2, y, v), (u + w / 2, y, v), 2 * r, DARK, 8, True)

    def bar(y):
        m.beam("RD_render", (-1.1, y, 0), (1.1, y, 0), 0.04, METAL, 6)
        for s in (-0.85, 0.85):
            plate(s, y, 0, 0.22)

    for u in (-2.9, -0.3):    # two bench presses; the bar of one has rolled off
        m.box("RD_render", u - 0.15, 0.4, -0.9, u + 0.15, 0.5, 0.5, tint(110, 44, 38))
        for v in (-0.7, 0.35):
            m.box("RD_render", u - 0.2, 0, v - 0.04, u + 0.2, 0.4, v + 0.04, METAL, "-y")
        for s in (-0.55, 0.55):
            m.beam("RD_render", (u + s, 0, -0.8), (u + s, 1.1, -0.8), 0.08, METAL, 4)
        with m.at(*((u, 0, -0.8, 0.0) if u < -1 else (u + 0.2, 0, 1.3, 0.3))):
            bar(1.12 if u < -1 else 0.26)
        f.stop(u - 0.6, u + 0.6, -0.95, 0.5, -0.3, 1.1)
    m.box("RD_render", 1.5, 0.35, -2.9, 4.1, 0.45, -2.5, METAL)    # dumb-bells on their rack
    for u in (1.6, 4.0):
        m.box("RD_render", u - 0.05, 0, -2.95, u + 0.05, 0.7, -2.45, METAL, "-y")
    for k in (0, 1, 3, 4, 6):
        for v in (-2.82, -2.58):
            plate(1.8 + 0.34 * k, 0.55, v, 0.1, 0.12)
    f.stop(1.5, 4.1, -2.95, -2.45, -0.3, 0.7)
    for k, u in enumerate((-4.2, -2.6, -1.0, 0.6)):    # pull-up bars, three heights
        m.post("RD_render", u, 2.6, 0, 2.7, 0.12, BLUE)
        f.stop(u - 0.08, u + 0.08, 2.52, 2.68, -0.3, 2.7)
        if k < 3:
            m.beam("RD_render", (u, 2.65 - 0.3 * k, 2.6), (u + 1.6, 2.65 - 0.3 * k, 2.6), 0.05, METAL, 6)
    for v in (1.4, 2.0):    # dip bars
        m.beam("RD_render", (2.2, 1.25, v), (4.0, 1.25, v), 0.06, METAL, 6)
        for u in (2.3, 3.9):
            m.beam("RD_render", (u, 0, v), (u, 1.25, v), 0.06, BLUE, 4)
    f.stop(2.2, 4.0, 1.35, 2.05, -0.3, 1.25)
    for k in range(4):    # lorry tyres to turn over
        m.drum("RD_render", 3.4, -0.4, 0.25 * k, 0.25 * k + 0.23, 0.55, RUBBER, 8, k == 3)
    f.stop(2.9, 3.9, -0.9, 0.1, -0.3, 1.0)
    m.sheet("RD_render", [(1.1, 0.06, 0.9), (1.7, 0.09, 0.8), (1.6, 0.06, 0.1), (1.0, 0.06, 0.3)], OVERALL)
    return f


def yard_table():
    """A steel table with four welded stools, a chess game stopped on it."""
    f = Yard()
    m = f.m
    m.box("RD_render", -0.46, 0.7, -0.46, 0.46, 0.76, 0.46, GREY)
    m.drum("RD_render", 0, 0, 0, 0.7, 0.08, DARK, 6, False)
    for a, b in ((0.75, 0), (-0.75, 0), (0, 0.75), (0, -0.75)):
        m.drum("RD_render", a, b, 0.42, 0.47, 0.17, GREY, 6)
        m.beam("RD_render", (a * 0.1, 0.2, b * 0.1), (a, 0.42, b), 0.06, DARK, 3)
    for k in range(8):
        a, b = -0.21 + 0.12 * (k % 4), -0.06 + 0.12 * (k // 4)
        m.quad("RD_render", [(a - 0.06, 0.765, b + 0.06), (a + 0.06, 0.765, b + 0.06), (a + 0.06, 0.765, b - 0.06), (a - 0.06, 0.765, b - 0.06)], DARK if (k + k // 4) % 2 else WHITE)
        if k % 3:
            m.drum("RD_render", a, b, 0.765, 0.85, 0.025, WHITE if k > 3 else RUST, 4, True, 0.012)
    m.drum("RD_render", 0.34, 0.3, 0.76, 0.86, 0.04, RED, 6)
    f.stop(-0.92, 0.92, -0.92, 0.92, -0.3, 0.76)
    return f


def pallets():
    """Relief supplies: a sheeted pallet, one cut open, empties beside it."""
    f = Yard()
    m, cloth = f.m, tint(96, 106, 82)

    def pallet(u, y, v, yaw):
        with m.at(u, y, v, yaw):
            for q in (-0.5, 0.0, 0.5):
                m.box("RD_render", -0.6, 0, q - 0.06, 0.6, 0.1, q + 0.06, TIMBER, "-y +y")
            m.box("RD_render", -0.6, 0.1, -0.56, 0.6, 0.14, 0.56, TIMBER)

    pallet(-0.9, 0, 0, 0.12)
    with m.at(-0.9, 0, 0, 0.12):
        m.box("RD_render", -0.52, 0.14, -0.48, 0.52, 1.0, 0.48, OLIVE, "-y +y")
        for s in (1, -1):    # the sheet hangs over it, uneven
            c = [(-0.62, 0.42, s * 0.56), (0.62, 0.3, s * 0.56), (0.5, 1.2, s * 0.44), (-0.5, 1.2, s * 0.44)]
            m.sheet("RD_render", c if s > 0 else [c[1], c[0], c[3], c[2]], cloth)
            c = [(s * 0.62, 0.35, 0.56), (s * 0.62, 0.35, -0.56), (s * 0.5, 1.2, -0.44), (s * 0.5, 1.2, 0.44)]
            m.sheet("RD_render", c if s > 0 else [c[1], c[0], c[3], c[2]], [k * 0.85 for k in cloth])
        m.quad("RD_render", [(-0.5, 1.2, 0.44), (0.5, 1.2, 0.44), (0.5, 1.2, -0.44), (-0.5, 1.2, -0.44)], [k * 1.1 for k in cloth])
    pallet(0.85, 0, 0.25, -0.2)
    with m.at(0.85, 0.14, 0.25, -0.2):
        for a, y, b in ((-0.3, 0, -0.25), (0.28, 0, -0.27), (-0.28, 0, 0.27), (0.3, 0, 0.25), (-0.26, 0.36, -0.2)):
            m.box("RD_render", a - 0.26, y, b - 0.24, a + 0.26, y + 0.35, b + 0.24, STRAW if b < 0 else SAND, "-y")
    f.stop(-1.6, 1.6, -0.65, 0.95, -0.3, 1.15)
    for k in range(3):
        pallet(2.4, 0.15 * k, -0.2, 0.09 * (-1) ** k)
    f.stop(1.75, 3.05, -0.8, 0.4, -0.3, 0.45)
    for u, v, t in ((-0.4, 1.6, 0.4), (0.9, 1.9, 1.2)):    # empty cartons
        with m.at(u, 0, v, t):
            m.box("RD_render", -0.3, 0.0, -0.22, 0.3, 0.3, 0.22, STRAW, "-y +y")
            m.quad("RD_render", [(-0.29, 0.27, 0.21), (0.29, 0.27, 0.21), (0.29, 0.27, -0.21), (-0.29, 0.27, -0.21)], (0.1, 0.09, 0.07))
        f.mark(u, v, 0.0)
    return f


def barrels():
    f = Yard()
    drums(f.m, ((-0.4, 0), (0.25, 0.1), (-0.05, -0.55)))
    f.m.beam("RD_render", (0.9, 0.3, 0.6), (1.5, 0.3, 1.2), 0.6, RUST, 8, True)
    f.m.quad("RD_render", [(0.5, 0.05, 1.7), (2.0, 0.05, 1.9), (2.2, 0.05, 0.8), (0.8, 0.05, 0.5)], BLACK)
    f.stop(-0.7, 0.55, -0.85, 0.4, -0.3, 0.9)
    f.stop(0.75, 1.65, 0.4, 1.4, -0.3, 0.6)
    return f


def bags():
    """A sandbag bay, open at the back, with an empty tripod and spent brass."""
    f = Yard()
    m = f.m
    f.solid += sandbags(m, (-2.0, 1.0), (2.0, 1.0), 4, seed=1)
    f.solid += sandbags(m, (-2.0, -0.9), (-2.0, 0.8), 3, seed=2)
    f.solid += sandbags(m, (2.0, -0.9), (2.0, 0.8), 3, seed=3)
    for a in (0.0, 2.1, 4.2):
        m.beam("RD_render", (0.2, 0.75, 0.2), (0.2 + 0.5 * np.sin(a), 0, 0.2 + 0.5 * np.cos(a)), 0.05, DARK, 3)
    m.box("RD_render", -1.4, 0, 0.2, -0.85, 0.32, 0.55, OLIVE, "-y")
    for k in range(6):
        m.box("RD_render", 0.4 + 0.13 * k, 0.045, -0.3 + 0.2 * (k % 3), 0.48 + 0.13 * k, 0.06, -0.27 + 0.2 * (k % 3), YELLOW, "-y")
    f.mark(-1.1, 0.4, 0.0)
    f.mark(0.4, 0.1, 0.0)
    return f


def last_post():
    """The guards' last stand west of the front door: tent, sandbags, radio, a row of shields. Front +v."""
    f = Yard()
    m = f.m
    tent(m, 0, -2.6, 0.0, OLIVE, False, (2.2, 2.6), 2.5)
    tent_walls(f, -2.6, 2.2, 2.6)
    cot(m, -1.65, 0, -3.9, blanket=OLIVE)
    f.stop(-2.05, -1.25, -4.9, -2.9, -0.3, 0.46)
    f.table(1.3, -4.65, 0.0, 1.3, 0.7, 0.75)
    m.box("RD_render", 0.9, 0.75, -4.85, 1.5, 1.1, -4.5, OLIVE, "-y")
    m.beam("RD_render", (1.4, 1.1, -4.7), (1.5, 1.7, -4.7), 0.03, DARK, 3)
    clutter(f, 1.7, 0.76, -4.5, 81, 3, (0.15, 0.12))
    f.solid += sandbags(m, (-4.6, 3.0), (-0.9, 3.0), 4, seed=6)
    f.solid += sandbags(m, (0.9, 3.2), (4.6, 3.2), 4, seed=7)
    f.solid += sandbags(m, (4.6, -0.6), (4.6, 2.9), 3, seed=8)
    for k in range(4):    # riot shields propped on the bags
        u = -4.2 + 0.85 * k
        m.sheet("RD_render", [(u, 0.05, 3.75), (u + 0.6, 0.05, 3.75), (u + 0.6, 1.15, 3.32), (u, 1.15, 3.32)], tint(58, 66, 78))
        m.quad("RD_render", [(u + 0.08, 0.72, 3.51), (u + 0.52, 0.72, 3.51), (u + 0.52, 0.98, 3.41), (u + 0.08, 0.98, 3.41)], (0.7, 0.8, 0.85))
    f.stop(-4.3, -0.95, 3.2, 3.75, -0.3, 1.1)
    f.stop(*crates(m, -3.9, 1.6, 3, OLIVE, 9))
    floodlight(m, 3.4, 1.9, 0.3)
    f.stop(3.1, 3.7, 1.6, 2.2, -0.3, 2.9)
    m.picture("blood", 0.4, 0.055, 1.4, 1.7, 1.9, "+y")
    fallen_chair(f, 2.2, 0.9, 0.0, 0.5, METAL)
    for k in range(10):
        m.box("RD_render", -2.6 + 0.27 * k, 0.045, 2.1 + 0.2 * (k % 3), -2.52 + 0.27 * k, 0.06, 2.13 + 0.2 * (k % 3), YELLOW, "-y")
    f.mark(-1.5, 2.2, 0.0)
    return f


def morgue():
    """A cold container beside the cell house and those who had to wait outside it. Front +v."""
    f = Yard()
    m = f.m
    container(m, -3.6, -0.6, 0, WHITE, open_=True)
    f.stop(-4.8, -2.4, -3.6, 2.4, -0.3, 2.55)
    m.box("RD_render", -4.4, 0.4, -4.1, -2.8, 2.0, -3.6, GREY, "+z")
    m.picture("vent", -3.6, 1.2, -4.11, 1.2, 1.2, "-z")
    m.picture("quarantine", -2.38, 1.9, -0.8, 3.4, 0.5, "+x")
    for k in range(8):
        u, v = -0.9 + 1.05 * (k % 4), -2.0 + 2.6 * (k // 4)
        bag(m, u, v, 0.05 * ((k * 3) % 5 - 2), WHITE if k in (2, 5) else BLACK)
        f.mark(u, v, 0.0, 0.4)
    f.table(4.6, -1.8, 0.0, 0.8, 1.6, 0.75, METAL)
    clutter(f, 4.6, 0.76, -1.8, 91, 5, (0.25, 0.55))
    for u, v in ((-0.4, 3.2), (3.4, 3.4)):
        trestle(m, u, v, 0.05)
        f.stop(u - 1.1, u + 1.1, v - 0.2, v + 0.2, -0.3, 0.95)
    m.picture("blood", 1.4, 0.05, 3.6, 1.2, 1.6, "+y")
    return f


# --- small fillers ------------------------------------------------------------------------------------

def one(maker, box):
    f = Yard()
    maker(f.m, 0, 0)
    f.stop(*box)
    return f


def scrub():
    """Where nobody mows: dry weeds, a lump of kerb, an old tyre."""
    f = Yard()
    m, rng = f.m, np.random.default_rng(95)
    for k in range(9):
        u, v = rng.normal(0, 0.9, 2)
        h, t = rng.uniform(0.5, 1.25), rng.uniform(0, 3)
        for j, a in enumerate((t, t + 1.6)):
            c, s = np.cos(a) * 0.3, np.sin(a) * 0.3
            m.sheet("RD_render", [(u - c * 0.3, 0, v - s * 0.3), (u + c * 0.3, 0, v + s * 0.3), (u + c * 1.6, h, v + s * 1.2), (u - c * 1.1, h * 0.8, v - s * 1.5)], (*LEAF, STRAW)[(k + j) % 4])
    m.drum("RD_render", 1.3, -0.7, 0, 0.24, 0.42, RUBBER, 8)
    with m.at(-1.2, 0, 0.9, 0.7):
        m.box("RD_render", -0.55, 0, -0.2, 0.5, 0.42, 0.22, CONCRETE, "-y")
    f.stop(-1.7, -0.7, 0.45, 1.35, -0.3, 0.42)
    f.marks.append((-1.0, 1.0, -1.0, 1.0, 0.0))
    return f


def road_lamp():
    """A 4.5 m lamp by the ring road."""
    f = Yard()
    m = f.m
    m.drum("RD_render", 0, 0, 0, 4.5, 0.08, METAL, 6, False, 0.05)
    m.beam("RD_render", (0, 4.4, 0), (0, 4.65, 1.0), 0.07, METAL, 4)
    m.box("RD_render", -0.14, 4.5, 0.8, 0.14, 4.66, 1.4, DARK)
    m.box("RD_render", -0.1, 4.48, 0.9, 0.1, 4.5, 1.35, LAMP, "+y")
    m.box("RD_render", -0.14, 0, -0.14, 0.14, 0.6, 0.14, GREEN, "-y")
    f.stop(-0.14, 0.14, -0.14, 0.14, -0.3, 4.5)
    return f


def square():
    """The offices' little square: flag at half mast, notice board, planters, a bench."""
    f = Yard()
    m = f.m
    m.drum("RD_render", 0, 0, 0, 0.42, 0.9, CONCRETE, 8)
    m.drum("RD_render", 0, 0, 0.42, 8.5, 0.07, WHITE, 6, False, 0.04)
    m.sheet("RD_render", [(0.05, 4.4, 0), (1.7, 4.0, 0.25), (1.6, 5.1, 0.3), (0.05, 5.6, 0)], tint(60, 78, 104))
    f.stop(-0.85, 0.85, -0.85, 0.85, -0.3, 0.45)
    for u in (-3.4, 3.4):
        f.solid_box("RD_render", u - 1.0, 0, -0.4, u + 1.0, 0.5, 0.4, CONCRETE, "-y +y")
        m.quad("RD_render", [(u - 0.95, 0.46, 0.36), (u + 0.95, 0.46, 0.36), (u + 0.95, 0.46, -0.36), (u - 0.95, 0.46, -0.36)], SOIL)
        for k in range(5):
            plant(m, u - 0.7 + 0.35 * k, 0.46, 0.0, 1 + k % 2, 1.0, np.random.default_rng(100 + k))
    with m.at(-3.4, 0, -1.9, np.pi):
        for a in (-1.2, 1.2):
            m.post("RD_render", a, 0, 0, 2.0, 0.09, TIMBER)
        m.box("RD_render", -1.15, 0.9, -0.04, 1.15, 1.95, 0.02, tint(94, 78, 60))
        for k, name in enumerate(("poster_evac", "poster_missing", "poster_strain", "poster_zone")):
            m.picture(name, -0.8 + 0.53 * k, 1.42, 0.03, 0.42, 0.58)
    f.stop(-4.6, -2.2, -1.98, -1.82, -0.3, 2.0)
    f.bench(3.4, -1.8, 0.0, 1.8)
    m.picture("papers", 0.6, 0.05, -1.9, 2.4, 1.8, "+y")
    return f


# --- where everything stands ----------------------------------------------------------------------------

CUTS = {(-60.0, FV), (45.0, -FV), (-FU, 30.0), (FU, -15.0), (60.0, FV)}


def ring():
    """The fence's segments: (whole ones, those cut open), without the gate and the gatehouse."""
    along = [(float(u), s * FV, 0.0) for s in (1, -1) for u in np.arange(-90.0, 91, SEG) if s < 0 or u not in (0.0, 15.0)]
    all_ = along + [(s * FU, float(v), EAST) for s in (-1, 1) for v in np.arange(-75.0, 76, SEG)]
    return [s for s in all_ if s[:2] not in CUTS], [s for s in all_ if s[:2] in CUTS]


def area(node, f, spots, cat="P", **kw):
    return Area(node, f.m, f.solid, spots=[tuple(map(float, s)) for s in spots], cat=cat, marks=f.marks, built=f.built, **kw)


def areas():
    whole, cut = ring()
    masts = [(s * (FU - 1.6), v, -s * EAST) for s in (-1, 1) for v in (-62, -32, 2, 46, 68)]
    masts += [(u, -FV + 1.6, 0) for u in (-72, -36, 0, 30, 66)] + [(u, FV - 1.6, NORTH) for u in (-76, -40, 34, 78)]
    gate, shop, plant_room = [(13, FV, 0)], [(-67, 8, EAST)], [(64, -6, WEST)]
    office, bunks = [(57, 58, 0), (68, 75, NORTH)], [(68, 58, 0), (57, 75, NORTH)]

    def room(name, *box, hall=False):
        """Measured 0.4 m inside its walls, which belong to the shell's own Area."""
        return Space(name, *box, 0.06, hall)

    return [
        area("Pr_fence", fence(), whole, "B"),
        area("Pr_fence_cut", fence_cut(), cut, "B"),
        area("Pr_mast", mast(), masts, "B"),
        area("Pr_sally", sally(), [(0, 0, 0)], "B"),
        area("Pr_gatehouse", gatehouse(), gate, "B", rooms=squares(5.0, 3.2),
             route=[(-2.6, 4.9, 0.0), (-2.6, 2.3, 0.06), (-2.6, -1.4, 0.06), (-2.6, -2.05, 0.06), (0.3, -2.05, 0.06), (1.2, -1.4, 0.06)]),
        area("Int_gatehouse", gatehouse_in(), gate, "B", spaces=[room("gate_search", -4.3, -0.7, -2.6, 2.6), room("gate_office", -0.1, 4.3, -2.6, 2.6)]),
        area("Pr_workshop", workshop(), shop, "B", rooms=squares(11.0, 6.0),
             route=[(-5.0, 7.6, 0.0), (-5.0, 5.0, 0.06), (-6.4, 1.6, 0.06), (-6.4, -1.2, 0.06), (-1.6, -1.6, 0.06), (0.2, -2.8, 0.06), (4.4, -2.1, 0.06), (8.9, -2.1, 0.06), (9.0, 1.3, 0.06)]),
        area("Int_workshop", workshop_in(), shop, "B",
             spaces=[room("workshop", -10.4, 3.0, -5.4, 5.4, hall=True), room("sewing_room", 4.0, 10.4, -5.4, -0.2), room("tool_crib", 4.0, 10.4, 0.8, 5.4)]),
        area("Pr_cabin", cabin(), office + bunks, "B", rooms=squares(4.2, 1.5), route=[(-1.6, 3.2, 0.0), (-1.6, 0.6, 0.06), (0.0, 0.3, 0.06)]),
        area("Int_cabin_office", cabin_office(), office, "B", spaces=[room("site_office", -3.6, 3.6, -0.95, 0.95)]),
        area("Int_cabin_bunks", cabin_bunks(), bunks, "B", spaces=[room("guard_bunks", -3.6, 3.6, -0.95, 0.95)]),
        area("Pr_power", power(), plant_room, "B", rooms=squares(3.2, 2.6), route=[(0.9, 4.2, 0.0), (0.9, 1.7, 0.06), (0.4, 0.2, 0.06)]),
        area("Int_power", power_in(), plant_room, "B", spaces=[room("generator_room", -2.6, 2.6, -2.0, 2.0)]),
        area("Pr_tanks", tanks(), [(80, -6, WEST)], "B"),
        area("Pr_polytunnel", tunnel(), [(-66, -22, EAST)], "B", rooms=[(0.0, -3.0, 3.0), (0.0, 3.0, 3.0)],
             route=[(0.0, 7.4, 0.0), (0.0, 5.1, 0.0), (1.25, 4.4, 0.0), (1.25, -5.0, 0.0), (0.0, -5.2, 0.0)], spaces=[Space("polytunnel", -2.6, 2.6, -5.6, 5.6, 0.0)]),
        area("Pr_bed", bed_plot(), [(u, v, 0) for v in (-19, -31.5) for u in (-91, -87, -83, -79)] + [(u, -34, 0) for u in (-72, -68, -64, -60)]),
        area("Pr_graves", graves(), [(-70, -58, EAST)]),
        area("Pr_car_a", car(tint(96, 108, 118)), [(-82.0, 70.4, NORTH + 0.03), (-65.6, 70.5, NORTH - 0.04), (-57.3, 57.6, 0.05), (-76.6, 57.4, -0.02)], "B"),
        area("Pr_car_b", car(tint(128, 58, 44), doors=True), [(-71.1, 70.2, NORTH + 0.05), (-49.1, 57.7, 0.0), (-60.0, 64.6, 1.25)], "B"),
        area("Pr_car_c", car(tint(150, 146, 126)), [(-54.6, 70.4, NORTH), (-84.8, 57.5, 0.03), (-68.3, 57.7, -0.06), (82.0, 50.0, 1.4)], "B"),
        area("Pr_car_burnt", car(SOOT, True), [(-46.4, 70.2, NORTH + 0.2), (-26.0, 52.0, 0.9), (76.0, -62.0, 2.2), (61.0, 47.0, 1.9), (46.6, 8.0, 0.15)], "B"),
        area("Pr_van", prison_van(), [(-13.0, 72.0, 0.4), (-24.0, 73.5, 0.05)], "B"),
        area("Pr_dock", dock(), [(0, -54.6, NORTH)], "B"),
        area("Pr_box_shut", box_shut(), [(-86.0, 14.0, 0), (-89.4, 13.6, 0.05), (86.0, -40.0, 0.1), (-88.0, -73.0, EAST), (89.0, 70.0, 0.02), (21.0, -65.0, EAST), (-61.0, 36.5, 0.1), (41.0, 56.5, 0.0), (72.0, -70.5, 1.3)], "B"),
        area("Pr_box_open", box_open(), [(-86.6, 3.0, NORTH + 0.1), (82.0, -39.5, 0.0), (92.5, 69.5, NORTH), (-22.0, -64.6, 0.25), (-64.6, 36.0, -0.05)], "B"),
        area("Pr_kennels", kennels(), [(70, 22, WEST)], "B"),
        area("Pr_seg_pens", seg_pens(), [(27.0, -49.5, 0)], "B"),
        area("Pr_laundry", laundry_line(), [(58.0, -27.0, 0), (58.0, -31.5, 0), (68.5, -27.0, 0), (68.5, -31.5, 0.04)]),
        area("Pr_refuse", refuse(), [(56.0, -50.0, 0), (64.0, -50.4, 0.1), (-13.0, -60.5, NORTH), (50.0, 27.0, EAST)]),
        area("Pr_med_tent", med_tent(), [(29.0, -21.0, WEST), (29.0, -11.5, WEST), (29.0, 12.0, WEST), (22.0, 30.0, NORTH), (12.0, 30.0, NORTH + 0.1)], "B"),
        area("Pr_cots", cots(), [(12.0, -15.0, 0), (20.6, -13.0, 0), (12.0, -5.0, 0), (12.5, 7.0, EAST), (20.6, 5.0, EAST), (13.0, 18.0, 0)]),
        area("Pr_barricade", barricade(), [(-7.2, -34.2, NORTH), (7.2, -34.4, 0)], "B"),
        area("Pr_queue", queue(), [(17.5, 62.3, 0), (17.5, 59.6, 0), (19.5, 56.9, 0), (17.5, 54.2, 0), (17.5, 51.5, 0), (31.0, 58.0, EAST)]),
        area("Pr_gym", gym(), [(-25, 25, 0)], spaces=[Space("exercise_yard", -8.4, 18.6, -54.6, 8.6, 0.0)]),
        area("Pr_table", yard_table(), [(-11.0, -23.0, 0.2), (-11.0, -16.0, 0), (-10.6, -9.0, 0.4), (-11.0, 10.0, 0), (-10.8, 17.0, 0.3), (-62.0, 48.5, 0.1), (63.0, 63.5, 0.2), (-54.0, 27.5, 0), (77.0, 66.0, 0.5), (64.5, -39.0, 0.3), (59.5, 30.0, 0.1), (-56.0, -51.5, 0.4)]),
        area("Pr_pallets", pallets(), [(24.0, 47.5, 0.2), (13.0, 47.0, 0), (20.0, -26.5, 0), (-55.0, 14.0, EAST), (-81.0, 20.0, 0), (-80.0, -2.0, 0.6), (12.0, -60.0, 0.1), (-52.0, -4.0, 0.3), (87.0, 57.0, 0.4),
                                         (34.0, -79.0, 0), (-50.0, -79.0, 0), (70.0, 40.0, 0.3), (-32.0, 48.0, 0.5), (22.5, 72.0, 0.2), (80.5, -53.5, 0.7), (-84.8, 36.0, 0.2), (-71.5, -11.0, 0.1), (27.0, -38.0, 0.1), (-47.0, -37.5, 1.5)]),
        area("Pr_barrels", barrels(), [(-55.0, 22.0, 0), (72.5, -14.0, 1.0), (-17.0, -78.0, 0), (72.0, -46.0, 0.6), (-78.0, 28.0, 2.0), (54.0, 6.0, 0), (18.0, -78.5, 1.0), (90.0, 30.0, 0), (-33.0, 62.0, 2.2), (10.5, -77.0, 0.4), (64.0, -17.8, 2.2), (-84.5, -51.0, 1.0), (36.0, 46.0, 0.2), (-46.6, 8.4, 0.5), (-46.6, -15.5, 1.9)]),
        area("Pr_bags", bags(), [(9.0, 66.0, 0), (-9.0, 47.0, 0), (36.0, -36.0, 0.8), (50.0, 48.5, -0.4), (-50.0, -62.0, -1.2), (-36.6, 49.0, 0.3)]),
        area("Pr_jersey", one(jersey, (-1.0, 1.0, -0.3, 0.3, -0.3, 0.9)),
             [(-6.0, 60.5, 0.3), (-6.4, 57.6, 1.3), (6.2, 60.2, -0.2), (-9.0, 41.5, 0.1), (-13.0, 41.0, 0), (47.0, 40.0, EAST), (47.2, 37.0, EAST + 0.2), (-46.8, 36.0, EAST), (-47.0, 33.0, EAST - 0.2),
              (36.8, -66.0, 0), (-36.0, -66.4, 0.1), (47.0, -66.0, 1.2), (-19.0, -41.0, 0.4), (17.5, -36.0, 0.2), (6.0, 44.5, 0.4), (5.6, 36.0, 1.4), (-5.6, 34.6, 1.7), (-20.0, 59.2, 0.1), (-17.0, 68.8, -0.1), (47.0, 62.6, 0.3), (-29.8, -67.6, 0.2), (-33.0, -76.6, 0.1)]),
        area("Pr_last_post", last_post(), [(-22.0, -36.5, 0)], "B"),
        area("Pr_floodlight", one(floodlight, (-0.35, 0.35, -0.35, 0.35, -0.3, 2.9)), [(16.0, 0.0, 0.4), (24.0, -18.0, -1.2), (17.0, 13.0, 2.0), (25.0, 50.0, -2.0), (14.0, -33.0, 0.3), (-31.0, -43.0, 0.6)]),
        area("Pr_morgue", morgue(), [(-28.0, -51.0, 0)], "B"),
        area("Pr_scrub", scrub(), [(-90, 45, 0), (-76, 43, 1), (-48, 47, 2), (-92, 28, 3), (-67, 27, 0.5), (-54, -13, 4), (-52, -28, 2), (-91, -44, 1), (-79, -43, 3), (-52, -45, 0),
                                     (-88, -60, 2), (-64, -76, 5), (-76, -74, 1), (54, 17, 1), (86, 16, 0), (84, 40, 2), (56, 36, 3), (92, 4, 4), (90, -22, 1), (78, -26, 5), (52, -16, 0),
                                     (92, -52, 2), (62, -66, 3), (88, -70, 1), (52, -76, 4), (66, -78, 0), (36, 66, 2), (44, 76, 1), (32, 74, 3), (-34, 78, 0), (85, 78, 2), (-93, -10, 1),
                                     (74, 8, 2), (48, -36, 5), (-12, -78, 3), (80, 31, 1), (54, -60, 4), (64, 9.5, 2), (87, -60, 0), (-56, -71, 3), (56, -40, 1), (-28, -77, 2), (80, -76, 2)]),
        area("Pr_road_lamp", road_lamp(), [(s * 37.8, v, s * EAST) for s in (-1, 1) for v in (-60, -38, -14, 14, 34.8)]
             + [(s * 46.2, v, -s * EAST) for s in (-1, 1) for v in (-70, -50, -27, -3, 20)]
             + [(-5.4, 12.0, EAST), (5.4, 13.0, WEST), (-24.0, 44.6, NORTH), (26.0, 44.6, NORTH), (5.4, 47.5, WEST), (-5.4, 24.0, EAST), (5.4, 0.0, WEST), (-5.0, -28.6, EAST)]),
        area("Pr_square", square(), [(62.5, 68.0, 0)]),
    ]
