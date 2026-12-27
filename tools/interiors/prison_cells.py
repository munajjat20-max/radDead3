"""The cell house's rooms marked C: intake, the stair halls, the dayroom, 23 cells and the solitary row.

Every prop is made in its own small frame (its back at z = 0, its front toward +z, the foot at y = 0)
and set down with `stamp`, which also turns, mirrors or tips it over with its colliders.
"""
import numpy as np

from world_kit import tint

from . import prison_plan as plan
from .common import Furnish

R = "RD_render"
FRONT, SIDE, BACK, LEFT = 0.0, np.pi / 2, np.pi, -np.pi / 2    # the yaw that turns a front to +v, +u, -v, -u
STEEL, PALE, IRON = tint(150, 156, 152), tint(180, 182, 172), tint(92, 100, 98)
BARS, CONCRETE, PAPER = tint(112, 122, 116), tint(158, 154, 144), tint(214, 208, 186)
STRIPE, STAIN, WET, LIT = tint(148, 142, 118), tint(118, 92, 62), tint(44, 46, 44), tint(226, 228, 206)
CARD, WOODEN, RED, KHAKI = tint(166, 134, 92), tint(142, 108, 72), tint(150, 52, 40), tint(120, 116, 84)
YELLOW, BLACK, BLUE = tint(188, 152, 52), tint(26, 27, 28), tint(74, 98, 126)
BLANKETS = [tint(104, 112, 92), tint(92, 106, 128), tint(140, 96, 76), tint(128, 128, 120), tint(120, 104, 72)]
BOOKS = [tint(140, 60, 46), tint(70, 96, 80), tint(150, 122, 74), tint(70, 82, 118), tint(178, 168, 140)]
W, DEEP, OPEN = 2.147, 2.6, 1.1    # a cell inside, and its door


# --- tools --------------------------------------------------------------------------------------

def stamp(f, k, u, y, v, yaw=0.0, flip=False, tip=0.0):
    """Adds the prop `k` to `f`: mirrored in x (its pictures stay readable), tipped over about x and
    put back on its feet, turned, then moved. Colliders become upright boxes round the turned ones."""
    c, s, a, b = np.cos(yaw), np.sin(yaw), np.cos(tip), np.sin(tip)
    turn = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]]) @ [[1, 0, 0], [0, a, -b], [0, b, a]] @ np.diag([-1.0 if flip else 1.0, 1, 1])
    move = np.array([u, y - (float((k.m.points() @ turn.T)[:, 1].min()) if tip else 0.0), v])
    for mat, (pos, normal, uv, colour, tris) in k.m.parts.items():
        into = f.m.parts.setdefault(mat, ([], [], [], [], []))
        base = 4 * len(into[0])
        into[0].extend(p @ turn.T + move for p in pos)
        into[1].extend(n @ turn.T for n in normal)
        into[2].extend(t[[1, 0, 3, 2]] if flip and mat != R else t for t in uv)
        into[3].extend(colour)
        into[4].extend(tuple(base + i for i in (t[::-1] if flip else t)) for t in tris)

    def turned(u0, u1, v0, v1, y0, y1):
        p = np.array([(p, q, r) for p in (u0, u1) for q in (y0, y1) for r in (v0, v1)]) @ turn.T + move
        (a0, b0, c0), (a1, b1, c1) = p.min(0), p.max(0)
        return tuple(map(float, (a0, a1, c0, c1, y if tip else b0, b1)))    # what lies on its side blocks down to the floor

    f.built |= {i + len(f.solid) for i in k.built}
    f.solid += [turned(*b) for b in k.solid]
    f.marks += [(*turned(*b[:4], b[4], b[4])[:4], y) for b in k.marks]


def slab(m, corner, a, b, c, colour, skip=()):
    """A slanted box from `corner` along three edges. `skip`: faces nobody sees, 0 to 5 for
    a's near and far end, b's, c's."""
    o, a, b, c = (np.array(x, float) for x in (corner, a, b, c))
    faces = [(o, c, b), (o + a, b, c), (o, a, c), (o + b, c, a), (o, b, a), (o + c, a, b)]
    right = np.dot(np.cross(a, b), c) > 0
    for n, (p, s, t) in enumerate(faces):
        if n not in skip:
            s, t = (s, t) if right else (t, s)
            m.quad(R, [p, p + s, p + s + t, p + t], colour)


def taper(m, x0, y0, z0, x1, y1, z1, colour, inset=0.03):
    """A box that gets narrower to its top, without a bottom (pillows, bags, sinks)."""
    low = [(x0, y0, z1), (x1, y0, z1), (x1, y0, z0), (x0, y0, z0)]
    top = [(x0 + inset, y1, z1 - inset), (x1 - inset, y1, z1 - inset), (x1 - inset, y1, z0 + inset), (x0 + inset, y1, z0 + inset)]
    for n in range(4):
        m.quad(R, [low[n], low[(n + 1) % 4], top[(n + 1) % 4], top[n]], colour)
    m.quad(R, top, colour)


def patch(m, x, y, z, w, d, colour, yaw=0.0):
    """Something flat: a page, a card, a dark hole."""
    with m.at(x, y, z, yaw):
        m.quad(R, [(-w / 2, 0, d / 2), (w / 2, 0, d / 2), (w / 2, 0, -d / 2), (-w / 2, 0, -d / 2)], colour)


def plate(m, x0, y0, x1, y1, z, colour):
    """A flat upright rectangle that faces +z."""
    m.quad(R, [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], colour)


def puddle(m, x, y, z, r, colour, seed=0):
    """A stain with an uneven edge."""
    rng = np.random.default_rng(seed)
    ring = [(x + np.sin(t) * r * q, y, z + np.cos(t) * r * q) for t, q in zip(np.arange(8) * np.pi / 4, rng.uniform(0.6, 1.1, 8))]
    for n in (0, 2, 4):
        m.quad(R, [ring[0], ring[n + 1], ring[n + 2], ring[n + 3]], colour)


def wall_quad(m, x, y0, y1, z0, z1, colour, lean=0.0):
    """A flat mark on a side wall: `x` near 0 faces +x, else -x. `lean` shifts its top."""
    c = [(x, y0, z1), (x, y0, z0), (x, y1, z0 + lean), (x, y1, z1 + lean)]
    m.quad(R, c if x < 1 else [c[1], c[0], c[3], c[2]], colour)


def book(m, x, y, z, yaw=0.0, colour=BOOKS[0], w=0.15, d=0.21, h=0.035):
    with m.at(x, y, z, yaw):
        m.box(R, -w / 2, 0, -d / 2, w / 2, h, d / 2, colour, "-y")


def cup(m, x, y, z, colour=PALE, h=0.1, r=0.04):
    m.drum(R, x, z, y, y + h, r * 0.8, colour, 6, True, r)


def tray(m, x, y, z, yaw=0.0, eaten=True):
    with m.at(x, y, z, yaw):
        taper(m, -0.2, 0.0, -0.14, 0.2, 0.025, 0.14, STEEL, -0.02)
        patch(m, -0.08, 0.03, 0.0, 0.17, 0.18, STAIN if eaten else KHAKI, 0.1)
        patch(m, 0.12, 0.03, 0.03, 0.1, 0.12, tint(170, 130, 60))


def shoes(m, x, z, yaw=0.0, colour=PALE, y=0.0):
    with m.at(x, y, z, yaw):
        for a in (-0.07, 0.07):
            taper(m, a - 0.045, 0.0, -0.13, a + 0.045, 0.09, 0.13, colour, 0.02)


def bag(m, x, z, yaw=0.0, colour=KHAKI, y=0.0):
    """A stuffed duffel."""
    with m.at(x, y, z, yaw):
        m.beam(R, (-0.32, 0.16, 0), (0.32, 0.16, 0), 0.32, colour, 6, True)
        for a in (-0.13, 0.13):
            m.beam(R, (a, 0.29, -0.09), (a, 0.42, 0.02), 0.03, BLACK, 3)
        m.beam(R, (-0.13, 0.42, 0.02), (0.13, 0.42, 0.02), 0.03, BLACK, 3)


def candle(m, x, y, z, h=0.12):
    m.beam(R, (x, y, z), (x, y + h, z), 0.045, PALE, 3)
    m.beam(R, (x, y + h, z), (x, y + h + 0.03, z), 0.012, YELLOW, 3)


def digits(m, n, x, y, z, right=1, h=0.2, colour=PAPER):
    """A stencilled number on a wall across v; `right` is the way one reads it (+1 or -1 along u)."""
    lit = {"0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd", "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg"}
    w, t = h * 0.5, h * 0.16
    seg = {"a": (0, h - t, w, h), "d": (0, 0, w, t), "g": (0, (h - t) / 2, w, (h + t) / 2), "b": (w - t, h / 2, w, h),
           "c": (w - t, 0, w, h / 2), "f": (0, h / 2, t, h), "e": (0, 0, t, h / 2)}
    text = str(n)
    for k, letter in enumerate(text):
        left = (k - len(text) / 2) * h * 0.72
        for s in lit[letter]:
            a, b, c, d = seg[s]
            m.quad(R, [(x + right * (left + p), y + q, z) for p, q in ((a, b), (c, b), (c, d), (a, d))], colour)


# --- a cell: x from the desk's wall (0) to the bunk's (W), z from the bars (0) to the window (DEEP) ---

def cell_front(k, state):
    """Fixed bars and a sliding door. `state`: open, jam (stuck a hand short of open) or off (off its rail)."""
    m, edge = k.m, OPEN - (0.08 if state == "jam" else 0.0)
    for x in np.arange(OPEN + 0.13, W, 0.15):
        m.beam(R, (x, 0, 0), (x, 2.4, 0), 0.036, BARS, 3)
    m.post(R, OPEN + 0.02, 0, 0, 2.4, 0.06, BARS)
    for y in (0.12, 1.3):
        m.beam(R, (OPEN, y, 0), (W, y, 0), 0.05, BARS, 3)
    leaf = Furnish()
    for x in np.linspace(0.02, 1.08, 8):
        leaf.m.beam(R, (x, 0.05, 0), (x, 2.3, 0), 0.036, STEEL, 3)
    for y in (0.07, 1.12, 2.28):
        leaf.m.beam(R, (0, y, 0), (1.1, y, 0), 0.05, STEEL, 3)
    leaf.m.box(R, 0.0, 0.95, -0.05, 0.16, 1.25, 0.04, IRON, "+z")
    if state == "off":
        stamp(k, leaf, OPEN + 0.12, 0.0, -0.36, -0.05, tip=0.12)
    else:
        stamp(k, leaf, edge, 0.0, -0.09)
    k._built(k.stop, edge, W + 0.06, -0.42 if state == "off" else -0.13, 0.05, 0.0, 2.78)
    k._built(k.stop, -0.08, OPEN, -0.05, 0.05, 2.4, 2.78)


def mattress(m, x0, y, z0, x1, z1, sag=0.03, colour=STRIPE):
    """0.1 thick, dented in the middle."""
    mid, top = (z0 + z1) / 2, y + 0.1
    for a, b, p, q in ((z0, mid, top, top - sag), (mid, z1, top - sag, top)):
        m.quad(R, [(x0, q, b), (x1, q, b), (x1, p, a), (x0, p, a)], colour)
        m.quad(R, [(x0, y, a), (x0, y, b), (x0, q, b), (x0, p, a)], colour)
    m.quad(R, [(x1, y, z0), (x0, y, z0), (x0, top, z0), (x1, top, z0)], colour)


def blanket(m, x0, y, z0, x1, z1, colour, drop=0.2):
    """Over the mattress, its edge hanging down unevenly."""
    mid, x = (z0 + z1) / 2, x0 - 0.02
    y += 0.112
    m.quad(R, [(x, y, z1), (x1, y, z1), (x1, y, z0), (x, y, z0 + 0.12)], colour)
    m.quad(R, [(x, y - drop * 1.3, z0 + 0.1), (x, y - drop * 0.7, mid), (x, y, mid), (x, y, z0 + 0.12)], colour)
    m.quad(R, [(x, y - drop * 0.7, mid), (x, y - drop, z1), (x, y, z1), (x, y, mid)], colour)


def bunk(k, tone, low="made", high="made"):
    """`low`, `high`: made, folded (blanket in a square), bare (mattress only) or none (steel pan)."""
    m, x0, x1, z0, z1 = k.m, W - 0.74, W - 0.03, 0.58, 2.51
    for x in (x0, x1):
        for z in (z0, z1):
            m.beam(R, (x, 0, z), (x, 1.72, z), 0.05, IRON, 3)
    for z in (z0, z1):
        m.beam(R, (x0, 1.7, z), (x1, 1.7, z), 0.045, IRON, 3)
    for y, state in ((0.36, low), (1.24, high)):
        m.box(R, x0, y - 0.05, z0, x1, y, z1, STEEL, "+x +z" + (" -y" if y < 1 else "") + (" +y" if state != "none" else ""))
        if state == "none":
            continue
        mattress(m, x0 + 0.02, y, z0 + 0.03, x1, z1 - 0.03)
        if state != "bare":
            taper(m, x0 + 0.12, y + 0.1, z1 - 0.4, x1 - 0.08, y + 0.2, z1 - 0.06, PALE, 0.05)
        if state == "made":
            blanket(m, x0 + 0.02, y, z0 + 0.1, x1, z1 - 0.5, tone)
        elif state == "folded":
            taper(m, x0 + 0.15, y + 0.09, z0 + 0.1, x1 - 0.15, y + 0.21, z0 + 0.45, tone, 0.02)
    k.stop(x0, W, z0, z1, 0.0, 1.36)


def toilet(k):
    """The steel toilet and sink in one, with its mirror."""
    m, z = k.m, DEEP
    m.box(R, 0.05, 0.0, z - 0.32, 0.49, 0.8, z, STEEL, "-y +z")
    taper(m, 0.03, 0.8, z - 0.36, 0.51, 0.86, z, PALE, 0.03)
    patch(m, 0.27, 0.866, z - 0.18, 0.3, 0.2, WET)
    m.beam(R, (0.27, 0.86, z - 0.05), (0.27, 0.98, z - 0.12), 0.03, PALE, 3)
    m.drum(R, 0.27, z - 0.48, 0.0, 0.41, 0.12, STEEL, 6, True, 0.2)
    patch(m, 0.27, 0.416, z - 0.48, 0.2, 0.22, WET, 0.5)
    m.quad(R, [(0.43, 1.15, z - 0.008), (0.11, 1.15, z - 0.008), (0.11, 1.55, z - 0.008), (0.43, 1.55, z - 0.008)], tint(178, 192, 194))
    k.stop(0.0, 0.5, z - 0.68, z, 0.0, 0.86)


def desk(k):
    m, z0, z1 = k.m, 0.76, 1.62
    m.box(R, 0.0, 0.72, z0, 0.39, 0.76, z1, STEEL, "-x")
    for z in (z0 + 0.12, z1 - 0.12):
        m.sheet(R, [(0.0, 0.42, z), (0.05, 0.42, z), (0.36, 0.72, z), (0.0, 0.72, z)], IRON)
    m.beam(R, (0.0, 0.25, 1.15), (0.44, 0.3, 1.15), 0.05, IRON, 3)
    m.beam(R, (0.44, 0.28, 1.15), (0.44, 0.44, 1.15), 0.06, IRON, 3)
    m.drum(R, 0.44, 1.15, 0.43, 0.47, 0.16, PALE, 8)
    k.stop(0.0, 0.39, z0, z1, 0.0, 0.76)


def shelf(k, rng, full=True):
    m = k.m
    m.box(R, 0.0, 1.42, 0.78, 0.23, 1.45, 1.6, STEEL, "-x")
    if full:
        at = 0.84
        for _ in range(int(rng.integers(3, 6))):
            t, h = rng.uniform(0.035, 0.06), rng.uniform(0.17, 0.24)
            m.box(R, 0.02, 1.45, at, 0.18, 1.45 + h, at + t, BOOKS[rng.integers(5)], "-x -y")
            at += t + 0.004
        cup(m, 0.1, 1.45, 1.3)
        m.box(R, 0.03, 1.45, 1.4, 0.17, 1.55, 1.56, CARD, "-x -y")
    m.sheet(R, [(0.03, 0.95, 1.9), (0.05, 0.93, 1.72), (0.02, 1.4, 1.75), (0.02, 1.4, 1.87)], BLANKETS[rng.integers(5)])    # a towel on its hook


def tally(m, x, y, z, groups, across=5):
    """Days scratched into a side wall in fives."""
    for n in range(groups):
        a, b = z + (n % across) * 0.24, y - (n // across) * 0.2
        for t in range(4):
            wall_quad(m, x, b, b + 0.13, a + t * 0.035, a + t * 0.035 + 0.012, PAPER, 0.01)
        wall_quad(m, x, b + 0.05, b + 0.07, a - 0.03, a + 0.15, PAPER)


# Each story dresses its cell; `STORIES` has its bunk (low, high), whether the shelf is full, and the door.
def tidy(k, rng):
    m = k.m
    m.picture("timetable", 0.006, 1.75, 1.15, 0.3, 0.38, "+x")
    book(m, 0.2, 0.76, 1.0, 0.0, BOOKS[1])
    book(m, 0.2, 0.795, 1.0, 0.1, BOOKS[3], 0.13, 0.19)
    cup(m, 0.12, 0.76, 1.42)
    shoes(m, W - 0.9, 1.1, SIDE)


def tossed(k, rng):
    m = k.m
    with m.at(0.95, 0, 1.55, 0.5):    # a mattress dragged half off
        slab(m, (-0.35, 0.02, -0.75), (0.68, 0, 0), (0, 0.02, 1.0), (0, 0.1, 0), STRIPE, (4,))
        slab(m, (-0.35, 0.04, 0.25), (0.68, 0, 0), (0.1, 0.42, 0.52), (0, 0.09, -0.05), STRIPE, (4,))
    m.picture("papers", 0.8, 0.012, 0.75, 1.0, 0.8, "+y")
    book(m, 0.6, 0.0, 0.5, 0.9, BOOKS[2])
    book(m, 1.1, 0.0, 0.4, 2.1, BOOKS[0])
    taper(m, 0.06, 0.76, 0.85, 0.34, 0.86, 1.25, PALE, 0.05)
    k.mark(0.95, 1.55, 0.0, 0.4)


def counted(k, rng):
    m = k.m
    tally(m, W - 0.006, 2.35, 0.75, 7, 7)
    tally(m, 0.006, 1.95, 0.55, 5)
    m.beam(R, (0.15, 0.775, 1.0), (0.24, 0.775, 1.12), 0.02, STEEL, 3)    # the sharpened spoon
    m.picture("poster_missing", W - 0.006, 1.0, 1.1, 0.16, 0.22, "-x")
    cup(m, 0.1, 0.76, 1.4, RED)


def barricaded(k, rng):
    m = k.m
    slab(m, (OPEN + 0.12, 0.02, 0.1), (0.72, 0, 0), (0.0, 1.88, -0.03), (0, 0, 0.1), STRIPE)    # the mattress up against the bars
    m.beam(R, (OPEN + 0.05, 1.05, 0.24), (W, 1.2, 0.24), 0.09, WOODEN, 4)
    for x in (OPEN + 0.2, W - 0.25):    # sheets knotted round the bars
        m.beam(R, (x, 1.1, -0.04), (x + 0.04, 1.16, 0.27), 0.06, PALE, 3)
    m.picture("hand", W - 0.55, 1.45, 0.203, 0.16, 0.22, "+z")
    m.picture("tag_help", 0.006, 1.95, 1.35, 1.5, 0.38, "+x")
    m.beam(R, (0.3, 0.03, 0.62), (0.75, 0.03, 0.42), 0.035, STEEL, 4)    # a table leg for a club
    k.stop(OPEN + 0.08, W, 0.05, 0.3, 0.0, 1.9)


def packed(k, rng):
    m = k.m
    bag(m, 1.62, 0.33, 0.15)
    with m.at(1.62, 0.36, 0.3, 0.1):
        m.beam(R, (-0.28, 0.06, 0), (0.28, 0.06, 0), 0.15, BLANKETS[1], 6, True)
    shoes(m, 0.75, 2.35, BACK, BLACK)
    patch(m, 0.2, 0.766, 1.2, 0.16, 0.22, PAPER, 0.3)    # the letter left behind
    m.picture("poster_evac", 0.006, 1.85, 1.2, 0.36, 0.48, "+x")
    k.mark(1.62, 0.33, 0.0, 0.25)


def drawings(k, rng):
    m = k.m
    for n in range(7):    # a child's sheets, taped in rows
        z, y, lean = 0.62 + (n % 4) * 0.33, 1.78 + (n // 4) * 0.34 + rng.uniform(-0.03, 0.03), rng.uniform(-0.03, 0.03)
        wall_quad(m, 0.006, y, y + 0.25, z, z + 0.24, PAPER, lean)
        wall_quad(m, 0.01, y + 0.03, y + 0.1, z + 0.03, z + 0.21, BOOKS[rng.integers(4)], lean * 0.3)
        wall_quad(m, 0.01, y + 0.14, y + 0.21, z + 0.05 + 0.03 * (n % 3), z + 0.13 + 0.03 * (n % 3), (YELLOW, RED, BLUE)[n % 3], 0.02)
    for n in range(4):
        with m.at(0.12 + 0.05 * n, 0.765, 1.0 + 0.09 * n, n * 0.9):
            m.beam(R, (-0.05, 0.01, 0), (0.05, 0.01, 0), 0.014, (RED, YELLOW, BLUE, BOOKS[1])[n], 3)
    patch(m, 0.22, 0.764, 1.4, 0.21, 0.28, PAPER, 0.2)


def shrine(k, rng):
    m, cloth = k.m, tint(150, 64, 52)
    patch(m, 0.225, 0.77, 1.19, 0.35, 0.78, cloth)
    m.quad(R, [(0.402, 0.55, 1.58), (0.402, 0.6, 0.8), (0.402, 0.77, 0.8), (0.402, 0.77, 1.58)], cloth)
    m.picture("star", 0.008, 1.22, 1.19, 0.26, 0.26, "+x")
    for z, y in ((0.92, 1.12), (1.46, 1.15), (1.19, 0.92)):
        m.picture("poster_missing", 0.008, y, z, 0.16, 0.21, "+x")
    for x, z, h in ((0.14, 0.86, 0.1), (0.2, 0.98, 0.16), (0.25, 1.09, 0.07), (0.15, 1.32, 0.13), (0.22, 1.5, 0.09)):
        candle(m, x, 0.775, z, h)
    for n in range(3):    # paper flowers
        patch(m, 0.33, 0.79, 1.17 + 0.08 * n, 0.07, 0.07, (RED, YELLOW, PALE)[n], n)
    with m.at(0.85, 0, 1.2, 0.1):    # a folded blanket to kneel on
        taper(m, -0.2, 0.0, -0.3, 0.2, 0.045, 0.3, BLANKETS[1], 0.02)


def flooded(k, rng):
    m, z = k.m, DEEP - 0.78
    m.beam(R, (0.07, 0.0, z), (0.07, 1.25, z), 0.06, STAIN, 4)    # the pipe that burst
    m.beam(R, (0.07, 1.42, z), (0.07, 2.78, z), 0.06, STAIN, 4)
    m.beam(R, (0.07, 1.25, z), (0.17, 1.33, z - 0.06), 0.06, STAIN, 4, True)
    wall_quad(m, 0.004, 0.0, 1.35, 1.5, 2.2, tint(96, 88, 64))
    wall_quad(m, 0.006, 0.0, 0.7, 1.35, 2.35, tint(74, 70, 54), 0.1)
    puddle(m, 0.95, 0.012, 1.7, 0.62, WET, 3)
    puddle(m, 0.75, 0.011, 0.8, 0.45, tint(66, 66, 60), 5)
    m.drum(R, 0.72, 1.98, 0.0, 0.28, 0.12, tint(120, 60, 48), 8, False, 0.15)
    patch(m, 0.72, 0.22, 1.98, 0.2, 0.2, WET, 0.4)


def climber(k, rng):
    m = k.m
    points = [(1.07, 1.75, DEEP - 0.05), (1.0, 1.3, DEEP - 0.12), (1.08, 0.75, DEEP - 0.1), (0.98, 0.25, DEEP - 0.2), (0.8, 0.04, DEEP - 0.5)]
    for n, (a, b) in enumerate(zip(points, points[1:])):    # knotted sheets from the window's bars
        m.beam(R, a, b, 0.085, PALE if n % 2 else STRIPE, 4)
        m.beam(R, np.array(b) - (0.05, 0.03, 0), np.array(b) + (0.05, 0.03, 0), 0.13, PALE, 4)
    m.picture("hand", 1.3, 1.05, DEEP - 0.006, 0.2, 0.27, "-z")
    m.picture("hand", 0.7, 1.2, DEEP - 0.006, 0.2, 0.27, "-z")
    m.picture("blood", 1.0, 0.012, 1.5, 0.7, 0.8, "+y")
    book(m, 0.2, 0.76, 1.1, 0.4, BOOKS[4])


def reader(k, rng):
    m = k.m
    for x, z, n in ((0.12, 0.45, 9), (0.33, 0.4, 5), (1.2, 2.4, 7)):
        for i in range(n):
            book(m, x + rng.uniform(-0.02, 0.02), i * 0.042, z, rng.uniform(-0.3, 0.3), BOOKS[(i * 3 + n) % 5], 0.17, 0.23, 0.04)
    patch(m, 0.2, 0.765, 1.1, 0.2, 0.3, PAPER, 0.2)
    patch(m, 0.19, 0.768, 1.4, 0.2, 0.28, PAPER, -0.3)
    m.picture("poster_strain", W - 0.006, 0.95, 1.4, 0.3, 0.4, "-x")


def trainer(k, rng):
    m = k.m
    m.beam(R, (0.62, 0.13, 0.42), (1.75, 0.13, 0.36), 0.035, WOODEN, 4)    # a mop handle and water bottles
    for x, z in ((0.68, 0.417), (1.69, 0.363)):
        for d in (-0.1, 0.1):
            m.drum(R, x, z + d, 0.0, 0.24, 0.085, BLUE, 6, True, 0.06)
    for n, name in enumerate(("poster_zone", "poster_evac", "poster_strain")):
        m.picture(name, 0.006, 1.82, 0.85 + 0.34 * n, 0.28, 0.37, "+x")
    m.sheet(R, [(W - 0.76, 0.9, 1.5), (W - 0.76, 0.95, 1.9), (W - 0.76, 1.24, 1.85), (W - 0.76, 1.24, 1.55)], PALE)
    shoes(m, 0.75, 2.3, 0.4, RED)


def digger(k, rng):
    m, z = k.m, DEEP - 0.006
    m.quad(R, [(1.36, 0.02, z), (0.62, 0.02, z), (0.56, 0.7, z), (1.28, 0.82, z)], CONCRETE)
    m.quad(R, [(1.28, 0.03, z - 0.003), (0.7, 0.03, z - 0.003), (0.64, 0.62, z - 0.003), (1.2, 0.73, z - 0.003)], BLACK)    # the hole behind the poster
    m.sheet(R, [(1.36, 0.42, z - 0.16), (0.9, 0.36, z - 0.22), (0.74, 1.05, z - 0.01), (1.26, 1.07, z - 0.01)], tint(176, 152, 104))
    for _ in range(6):
        with m.at(1.0 + rng.uniform(-0.3, 0.3), 0, DEEP - rng.uniform(0.15, 0.5), rng.uniform(0, 3)):
            taper(m, -0.06, 0.0, -0.05, 0.06, rng.uniform(0.03, 0.045), 0.05, CONCRETE, 0.02)
    m.beam(R, (0.65, 0.02, 1.9), (0.85, 0.02, 1.8), 0.03, STEEL, 3)
    m.picture("timetable", 0.006, 1.8, 1.2, 0.26, 0.34, "+x")


def chess(k, rng):
    m = k.m
    y, x, z = 0.475, W - 0.42, 1.35
    m.box(R, x - 0.17, y, z - 0.17, x + 0.17, y + 0.03, z + 0.17, WOODEN, "-y +x")
    for a in range(4):
        for b in range(2):
            patch(m, x - 0.12 + a * 0.08, y + 0.033, z - 0.12 + ((a + 2 * b) % 4) * 0.08, 0.08, 0.08, PAPER)
    for n in range(6):
        p, q, h = x + rng.uniform(-0.13, 0.13), z + rng.uniform(-0.13, 0.13), rng.uniform(0.05, 0.09)
        m.beam(R, (p, y + 0.03, q), (p, y + 0.03 + h, q), 0.035, PALE if n % 2 else BLACK, 3)
    m.drum(R, W - 1.0, 1.35, 0.0, 0.3, 0.17, CARD, 6)    # a tub to sit on
    m.picture("poster_zone", 0.006, 1.85, 1.2, 0.33, 0.44, "+x")
    cup(m, 0.12, 0.76, 1.0)
    tray(m, 0.2, 0.76, 1.38, SIDE)


def bitten(k, rng):
    m = k.m
    m.picture("blood", W - 0.4, 0.485, 1.5, 0.62, 0.9, "+y")
    m.picture("blood", 0.95, 0.012, 0.9, 0.9, 1.0, "+y")
    m.picture("hand", 0.006, 1.1, 0.45, 0.2, 0.27, "+x")
    m.picture("tag_dead", W - 0.006, 2.1, 1.4, 1.5, 0.38, "-x")
    m.box(R, 0.1, 0.76, 0.95, 0.3, 0.9, 1.25, PALE, "-y -x")    # a first-aid box, too late
    m.picture("cross_red", 0.302, 0.83, 1.1, 0.1, 0.1, "+x")
    for x, z, a in ((0.75, 1.5, 0.3), (0.65, 0.5, 1.4), (1.05, 2.3, 2.2)):    # bandages
        patch(m, x, 0.015, z, 0.09, 0.45, PALE, a)


STORIES = {tidy: ("made", "folded", True, "open"), tossed: ("none", "bare", False, "open"), counted: ("made", "bare", True, "jam"),
           barricaded: ("made", "none", False, "jam"), packed: ("bare", "folded", False, "open"), drawings: ("made", "made", True, "open"),
           shrine: ("folded", "made", True, "open"), flooded: ("bare", "made", False, "open"), climber: ("none", "bare", True, "open"),
           reader: ("made", "folded", True, "open"), trainer: ("folded", "made", False, "open"), digger: ("made", "bare", True, "jam"),
           chess: ("made", "made", True, "open"), bitten: ("bare", "made", True, "off")}
FRONT_ROW = (tossed, reader, packed, counted, chess, flooded, drawings, tidy, barricaded, shrine, trainer, bitten, digger)
REAR_ROW = (climber, tidy, barricaded, drawings, bitten, reader, counted, packed, flooded, tossed)


def cell(story, seed):
    k, rng = Furnish(), np.random.default_rng(seed)
    low, high, full, door = STORIES[story]
    cell_front(k, door)
    bunk(k, BLANKETS[seed % 5], low, high)
    toilet(k)
    desk(k)
    shelf(k, rng, full)
    story(k, rng)
    return k


# --- furniture of the halls ---------------------------------------------------------------------

def mess_table(top=(), under=False):
    """A steel table for four with its stools welded on. Its collider is the top: a body pushes past stools.
    `under`: with the undersides, for one that lies on its side."""
    k = Furnish()
    m = k.m
    m.beam(R, (0, 0, 0), (0, 0.72, 0), 0.16, IRON, 6)
    m.drum(R, 0, 0, 0.72, 0.76, 0.54, STEEL, 8)
    for a in np.arange(4) * np.pi / 2 + np.pi / 4:
        x, z = 0.78 * np.sin(a), 0.78 * np.cos(a)
        m.beam(R, (0, 0.2, 0), (x, 0.32, z), 0.06, IRON, 3)
        m.beam(R, (x, 0.3, z), (x, 0.44, z), 0.06, IRON, 3)
        m.drum(R, x, z, 0.43, 0.47, 0.16, PALE, 6)
        if under:
            below(m, x, 0.43, z, 0.16, 6, IRON)
    if under:
        below(m, 0, 0.72, 0, 0.54, 8, IRON)
    for thing, *at in top:
        thing(m, *at)
    k.stop(-0.48, 0.48, -0.48, 0.48, 0.0, 0.76)
    return k


def below(m, x, y, z, r, sides, colour):
    """The underside of a round top."""
    ring = [(x + r * np.sin(t), y, z + r * np.cos(t)) for t in np.arange(sides) * 2 * np.pi / sides]
    for n in range(0, sides - 2, 2):
        m.quad(R, [ring[n + 3], ring[n + 2], ring[n + 1], ring[0]], colour)


def cards(m, x, z, seed=0):
    rng = np.random.default_rng(seed)
    for n in range(9):
        patch(m, x + rng.uniform(-0.2, 0.2), 0.765 + n * 0.001, z + rng.uniform(-0.2, 0.2), 0.065, 0.095, PAPER if n % 3 else RED, rng.uniform(0, 3))


def spill(m, x, z):
    puddle(m, x, 0.764, z, 0.16, STAIN, 4)
    with m.at(x + 0.1, 0.8, z, 0.7):
        m.beam(R, (-0.05, 0, 0), (0.05, 0, 0), 0.075, PALE, 6, True)


def dominoes(m, x, z):
    for n in range(8):
        with m.at(x - 0.25 + 0.07 * n, 0.76, z + 0.05 * np.sin(n), 0.3 * n):
            m.box(R, -0.03, 0, -0.015, 0.03, 0.015, 0.015, PALE if n % 2 else BLACK, "-y")


def on(what):
    """Puts a small thing with a (m, x, y, z, ...) signature on a mess table's top."""
    return lambda m, x, z, *more: what(m, x, 0.76, z, *more)


def seat():
    k = Furnish()
    k.chair(0, 0, 0, colour=tint(112, 128, 122))
    return k


def locker(n=3, colour=tint(112, 128, 130), ajar=1, high=1.85):
    """A row of narrow lockers, number `ajar` hanging open."""
    k = Furnish()
    m, w, top = k.m, 0.4, high - 0.06
    m.box(R, 0, 0, 0, n * w, high, 0.48, colour, "-y -z")
    for i in range(n):
        x = i * w
        if i == ajar:
            plate(m, x + 0.03, 0.1, x + w - 0.03, top, 0.485, BLACK)
            m.sheet(R, [(x + w - 0.03, 0.1, 0.49), (x + w + 0.1, 0.1, 0.82), (x + w + 0.1, top, 0.82), (x + w - 0.03, top, 0.49)], colour)
            m.quad(R, [(x + 0.08, 0.7, 0.49), (x + 0.3, 0.6, 0.49), (x + 0.26, 1.5, 0.49), (x + 0.12, 1.5, 0.49)], KHAKI)
            continue
        plate(m, x + 0.02, 0.1, x + w - 0.02, top, 0.49, [c * 1.25 for c in colour])
        for y in (1.5, 1.56, 1.62):
            plate(m, x + 0.1, y, x + 0.3, y + 0.025, 0.494, BLACK)
        m.box(R, x + 0.32, 0.9, 0.49, x + 0.35, 1.02, 0.51, PALE, "-z -y")
    k.stop(0, n * w, 0, 0.49, 0, high)
    return k


def crate(w=0.6, h=0.5, d=0.5, colour=WOODEN):
    k = Furnish()
    m = k.m
    m.box(R, -w / 2, 0, -d / 2, w / 2, h, d / 2, colour, "-y")
    for y in (0.0, h - 0.09):
        m.box(R, -w / 2 - 0.02, y, -d / 2 - 0.02, w / 2 + 0.02, y + 0.09, d / 2 + 0.02, [c * 1.2 for c in colour], "-y +y" if y == 0 else "-y")
    k.stop(-w / 2, w / 2, -d / 2, d / 2, 0, h)
    return k


def carton(solid=True):
    """A cardboard box, its flaps up."""
    k, w, h, d = Furnish(), 0.45, 0.4, 0.4
    m = k.m
    m.box(R, -w / 2, 0, -d / 2, w / 2, h, d / 2, CARD, "-y +y")
    patch(m, 0, h - 0.06, 0, w - 0.01, d - 0.01, tint(70, 56, 42))
    m.sheet(R, [(-w / 2, h, d / 2), (w / 2, h, d / 2), (w / 2, h + 0.08, d / 2 + 0.14), (-w / 2, h + 0.08, d / 2 + 0.14)], CARD)
    m.sheet(R, [(w / 2, h, d / 2), (w / 2, h, -d / 2), (w / 2 + 0.12, h - 0.1, -d / 2), (w / 2 + 0.12, h - 0.1, d / 2)], CARD)
    if solid:
        k.stop(-w / 2, w / 2, -d / 2, d / 2, 0, h)
    else:
        k.mark(0, 0, 0)
    return k


def bin_(colour=tint(96, 110, 100)):
    k = Furnish()
    k.m.drum(R, 0, 0, 0, 0.72, 0.23, colour, 8, False, 0.28)
    k.m.drum(R, 0, 0, 0.7, 0.74, 0.29, [c * 1.3 for c in colour], 8, False)
    patch(k.m, 0, 0.6, 0, 0.36, 0.36, WET, 0.4)
    taper(k.m, -0.14, 0.58, -0.12, 0.12, 0.8, 0.14, BLACK, 0.06)
    k.stop(-0.26, 0.26, -0.26, 0.26, 0, 0.74)
    return k


def stretcher():
    """An ambulance trolley, 2 m along x, straps hanging."""
    k = Furnish()
    m = k.m
    for z in (-0.28, 0.28):
        m.beam(R, (-0.98, 0.62, z), (0.98, 0.62, z), 0.05, STEEL, 4)
        m.beam(R, (-0.7, 0.62, z), (0.6, 0.1, z), 0.04, STEEL, 3)
        m.beam(R, (0.7, 0.62, z), (-0.6, 0.1, z), 0.04, STEEL, 3)
        m.beam(R, (-0.4, 0.86, z), (0.5, 0.86, z), 0.035, PALE, 3)
        for x in (-0.4, 0.5):
            m.beam(R, (x, 0.62, z), (x, 0.86, z), 0.03, PALE, 3)
        for x in (-0.62, 0.62):
            m.beam(R, (x, 0.08, z - 0.025), (x, 0.08, z + 0.025), 0.16, BLACK, 6, True)
    slab(m, (-0.95, 0.65, -0.26), (1.35, 0, 0), (0, 0, 0.52), (0, 0.1, 0), PALE, (4,))
    slab(m, (0.4, 0.65, -0.26), (0.5, 0.3, 0), (0, 0, 0.52), (-0.05, 0.1, 0), PALE, (4,))
    m.picture("blood", -0.1, 0.758, 0.0, 0.5, 0.48, "+y")
    for x in (-0.6, 0.15):
        m.sheet(R, [(x, 0.32, 0.32), (x + 0.07, 0.3, 0.33), (x + 0.07, 0.75, 0.275), (x, 0.75, 0.275)], BLACK)
    k.stop(-0.98, 0.98, -0.31, 0.31, 0, 0.76)
    return k


def hose():
    """A fire hose in its red wall case, the glass gone, the hose run out over the floor."""
    k = Furnish()
    m = k.m
    m.box(R, -0.35, 0.9, 0, 0.35, 1.6, 0.18, RED, "-z")
    plate(m, -0.3, 0.95, 0.3, 1.55, 0.184, BLACK)
    ring = [(0.24 * np.sin(t), 1.25 + 0.24 * np.cos(t), 0.19) for t in np.arange(8) * np.pi / 4]
    line = [(0.1, 1.02, 0.19), (0.16, 0.5, 0.2), (0.2, 0.03, 0.24), (0.7, 0.03, 0.35), (1.0, 0.03, 0.22)]
    for a, b in [*zip(ring, ring[1:] + ring[:1]), *zip(line, line[1:])]:
        m.beam(R, a, b, 0.06, PAPER, 3)
    return k


def board(w=1.6, h=0.95, seed=0):
    """A cork board with what the block was told."""
    k, rng = Furnish(), np.random.default_rng(seed)
    m = k.m
    m.box(R, -w / 2, 1.1, 0, w / 2, 1.1 + h, 0.03, WOODEN, "-z")
    plate(m, -w / 2 + 0.04, 1.14, w / 2 - 0.04, 1.06 + h, 0.034, CARD)
    for n, name in enumerate(("timetable", "poster_zone", "poster_strain", "poster_missing")[:int(w / 0.4)]):
        m.picture(name, -w / 2 + 0.24 + n * 0.37, 1.1 + h * 0.62 + rng.uniform(-0.03, 0.03), 0.042, 0.3, 0.4)
    for n in range(int((w - 0.1) / 0.34)):
        x, y = -w / 2 + 0.1 + n * 0.34, 1.17 + rng.uniform(0, 0.04)
        m.quad(R, [(x, y, 0.038), (x + 0.15, y + 0.01, 0.038), (x + 0.14, y + 0.14, 0.038), (x - 0.01, y + 0.13, 0.038)], PAPER)
    return k


def lamp(long=1.3, fallen=False):
    """A strip light under the ceiling; a fallen one hangs by one end."""
    k = Furnish()
    m, h, drop = k.m, long / 2, 0.55 if fallen else 0.0
    slab(m, (-h, 2.66, -0.1), (long, -drop, 0), (0, 0, 0.2), (0, 0.08, 0), IRON)
    slab(m, (-h + 0.06, 2.62, -0.06), (long - 0.12, -drop * 0.92, 0), (0, 0, 0.12), (0, 0.045, 0), WET if fallen else LIT, (5,))
    if fallen:
        m.beam(R, (h, 2.2, 0), (h - 0.1, 2.78, 0), 0.02, BLACK, 3)
    return k


def phone(hung=True):
    """A wall phone in its hood, or with its handset left swinging."""
    k = Furnish()
    m = k.m
    for s in (-0.3, 0.3):
        m.sheet(R, [(s, 1.15, 0), (s, 1.15, 0.2), (s, 1.75, 0.32), (s, 1.75, 0)], BLUE)
    m.box(R, -0.31, 1.75, 0, 0.31, 1.79, 0.33, BLUE, "-z")
    m.box(R, -0.13, 1.22, 0, 0.13, 1.62, 0.1, STEEL, "-z")
    plate(m, 0.0, 1.28, 0.1, 1.42, 0.104, BLACK)
    if hung:
        m.beam(R, (-0.08, 1.3, 0.13), (-0.08, 1.52, 0.13), 0.05, BLACK, 4)
    else:
        m.beam(R, (-0.08, 1.26, 0.1), (-0.12, 0.72, 0.13), 0.018, BLACK, 3)
        m.beam(R, (-0.17, 0.74, 0.13), (-0.08, 0.54, 0.15), 0.05, BLACK, 4)
    return k


def television():
    """An old set on a wall bracket, its tube broken."""
    k = Furnish()
    m = k.m
    m.beam(R, (0, 2.3, 0), (0, 2.2, 0.35), 0.07, IRON, 4)
    slab(m, (-0.42, 1.88, 0.3), (0.84, 0, 0), (0, 0.6, 0.12), (0, -0.05, 0.28), BLACK)
    m.quad(R, [(-0.36, 1.89, 0.596), (0.36, 1.89, 0.596), (0.36, 2.37, 0.692), (-0.36, 2.37, 0.692)], tint(84, 104, 104))
    m.quad(R, [(-0.1, 2.02, 0.63), (0.06, 1.97, 0.62), (0.26, 2.28, 0.682), (0.02, 2.16, 0.658)], BLACK)
    return k


def guard_post():
    """A caged desk at the block's end, its open side at +x, 2.6 by 2.35."""
    k = Furnish()
    m, green = k.m, tint(92, 112, 104)
    m.box(R, -1.3, 0, 1.85, 1.3, 0.95, 2.35, green, "-y")
    m.box(R, -1.36, 0.95, 1.79, 1.36, 1.0, 2.4, WOODEN, "-y")
    m.box(R, -1.3, 0, 0.7, -0.85, 0.95, 1.85, green, "-y +z")
    m.box(R, -1.36, 0.95, 0.66, -0.8, 1.0, 1.79, WOODEN, "-y +z")
    m.picture("hazard", 0.0, 0.16, 2.355, 2.5, 0.12)
    m.picture("lockdown", 0.0, 0.6, 2.36, 2.0, 0.3)
    for x, z in ((-1.3, 2.33), (0.0, 2.33), (1.3, 2.33), (-1.3, 0.7)):
        m.post(R, x, z, 1.0, 2.5, 0.06, IRON)
    m.beam(R, (-1.3, 2.5, 2.33), (1.3, 2.5, 2.33), 0.07, IRON)
    m.beam(R, (-1.3, 2.5, 0.7), (-1.3, 2.5, 2.33), 0.07, IRON)
    m.both("fence", -0.65, 1.78, 2.33, 1.28, 1.4)
    m.both("fence", -1.3, 1.78, 1.5, 1.6, 1.4, "z")
    for x, yaw, lit in ((-0.75, 0.25, False), (-0.15, 0.0, True), (0.45, -0.2, False)):    # monitors toward the guard, one still on
        with m.at(x, 1.0, 2.1, yaw):
            m.box(R, -0.22, 0.06, -0.12, 0.22, 0.42, 0.16, BLACK)
            m.quad(R, [(0.18, 0.1, -0.125), (-0.18, 0.1, -0.125), (-0.18, 0.38, -0.125), (0.18, 0.38, -0.125)], tint(120, 190, 160) if lit else tint(46, 54, 56))
            m.box(R, -0.08, 0, -0.06, 0.08, 0.06, 0.08, BLACK, "-y +y")
    m.box(R, 0.8, 1.0, 1.95, 1.1, 1.14, 2.15, IRON, "-y")    # the radio
    m.beam(R, (1.05, 1.14, 2.1), (1.05, 1.5, 2.12), 0.015, BLACK, 3)
    cup(m, 0.75, 1.0, 1.87, RED)
    book(m, -1.05, 1.0, 1.0, 0.2, BLUE, 0.25, 0.34, 0.04)
    patch(m, -1.08, 1.005, 1.45, 0.21, 0.3, PAPER, 0.3)
    m.box(R, -1.4, 1.35, 0, -0.5, 1.95, 0.05, WOODEN, "-z")    # the key board, most of one row gone
    for n in (0, 1, 2, 3, 5, 6, 10):
        x, y = -1.3 + 0.14 * (n % 6), 1.8 - 0.28 * (n // 6)
        plate(m, x - 0.02, y - 0.12, x + 0.02, y, 0.06, YELLOW)
    m.picture("panel", 0.95, 1.6, 0.01, 0.7, 0.35)
    m.picture("papers", 0.4, 0.012, 1.0, 1.2, 0.9, "+y")
    stamp(k, seat(), 0.3, 0, 1.0, 2.4, tip=-np.pi / 2)
    k.stop(-1.3, 1.3, 1.85, 2.35, 0, 0.95)
    k.stop(-1.3, -0.85, 0.7, 1.85, 0, 0.95)
    return k


def washing():
    """A pipe rail on two feet, sheets and overalls over it, 2 m along x."""
    k = Furnish()
    m = k.m
    for x in (-1.0, 1.0):
        m.beam(R, (x, 0, 0), (x, 1.5, 0), 0.05, STEEL, 4)
        m.beam(R, (x, 0.03, -0.3), (x, 0.03, 0.3), 0.05, STEEL, 3)
    m.beam(R, (-1.0, 1.5, 0), (1.0, 1.5, 0), 0.05, STEEL, 4)
    for x0, x1, low, back, tone in ((-0.95, -0.35, 0.55, 0.9, PALE), (-0.28, 0.12, 0.7, 0.85, tint(176, 108, 56)), (0.2, 0.9, 0.42, 1.0, BLANKETS[1])):
        m.sheet(R, [(x0, low, 0.09), (x1, low + 0.06, 0.07), (x1, 1.53, 0.02), (x0, 1.53, 0.02)], tone)
        m.sheet(R, [(x1, back, -0.08), (x0, back + 0.05, -0.08), (x0, 1.53, -0.02), (x1, 1.53, -0.02)], tone)
    k.stop(-1.02, 1.02, -0.1, 0.1, 0, 1.45)
    return k


def mop():
    k = Furnish()
    m = k.m
    m.box(R, -0.2, 0.06, -0.16, 0.2, 0.34, 0.16, YELLOW, "-y +y")
    patch(m, 0, 0.27, 0, 0.39, 0.31, WET)
    m.beam(R, (0.05, 0.2, 0.0), (0.25, 1.45, -0.1), 0.035, WOODEN, 3)
    puddle(m, 0.4, 0.011, 0.2, 0.42, tint(64, 64, 58), 9)
    k.stop(-0.2, 0.2, -0.16, 0.16, 0, 0.4)
    return k


def bench(w):
    """A steel wall bench with a cuff rail."""
    k = Furnish()
    m = k.m
    m.box(R, -w / 2, 0.42, 0.02, w / 2, 0.47, 0.42, STEEL, "-z")
    for x in (-w / 2 + 0.2, w / 2 - 0.2):
        m.box(R, x - 0.03, 0, 0.05, x + 0.03, 0.42, 0.36, IRON, "-y +y -z")
    m.beam(R, (-w / 2, 0.8, 0.08), (w / 2, 0.8, 0.08), 0.045, PALE, 4)
    for x in (-w / 2, 0, w / 2):
        m.beam(R, (x, 0.8, 0), (x, 0.8, 0.08), 0.04, PALE, 3)
    for x in (-0.4, 0.5):    # cuffs
        m.beam(R, (x, 0.79, 0.09), (x + 0.03, 0.6, 0.1), 0.015, BLACK, 3)
        m.beam(R, (x - 0.02, 0.57, 0.1), (x + 0.08, 0.57, 0.1), 0.05, BLACK, 4, True)
    k.stop(-w / 2, w / 2, 0, 0.42, 0, 0.47)
    return k


def detector():
    """A walk-through metal detector, 1.3 m clear."""
    k = Furnish()
    m = k.m
    for s in (-1, 1):
        m.box(R, s * 0.66, 0, -0.3, s * 0.8, 2.15, 0.3, PALE, "-y +y")
        plate(m, s * 0.73 - 0.04, 0.3, s * 0.73 + 0.04, 1.9, 0.304, BLUE)
        k.stop(min(s * 0.66, s * 0.8), max(s * 0.66, s * 0.8), -0.3, 0.3, 0, 2.15)
    m.box(R, -0.8, 2.15, -0.3, 0.8, 2.4, 0.3, PALE)
    plate(m, 0.3, 2.24, 0.38, 2.32, 0.304, RED)
    plate(m, 0.45, 2.24, 0.53, 2.32, 0.304, tint(60, 80, 60))
    return k


def property_store():
    """The rack with everyone's things, in tagged bags and boxes."""
    k, rng = Furnish(), np.random.default_rng(7)
    m = k.m
    for x in (0.0, 1.35, 2.7):
        m.box(R, x, 0, 0, x + 0.04, 1.9, 0.44, IRON, "-y -z")
    for h in (0.12, 0.7, 1.28, 1.86):
        m.box(R, 0.04, h, 0, 2.7, h + 0.03, 0.44, STEEL, "-x -z +x" + (" -y" if h < 1 else ""))
        for n in range(6):
            x, tone = 0.1 + n * 0.44, (CARD, KHAKI, CARD, BLANKETS[2], CARD, BLANKETS[1])[(n + int(h * 5)) % 6]
            if h > 1.8 and n % 2 or rng.random() < 0.22:
                continue
            taper(m, x, h + 0.03, 0.05, x + 0.34, h + rng.uniform(0.26, 0.42), 0.41, tone, 0.05 if tone != CARD else 0.0)
            plate(m, x + 0.1, h + 0.1, x + 0.24, h + 0.18, 0.415, PAPER)
    k.stop(0, 2.74, 0, 0.44, 0, 1.92)
    return k


def camera():
    k = Furnish()
    m = k.m
    for a in np.arange(3) * 2.094:
        m.beam(R, (0, 1.25, 0), (0.24 * np.sin(a), 0, 0.24 * np.cos(a)), 0.035, BLACK, 3)
    m.box(R, -0.1, 1.25, -0.12, 0.1, 1.42, 0.1, BLACK)
    m.beam(R, (0, 1.33, 0.1), (0, 1.33, 0.22), 0.11, IRON, 6, True)
    k.stop(-0.14, 0.14, -0.14, 0.14, 0, 1.4)
    return k


def food_trolley():
    k = Furnish()
    m = k.m
    for x in (-0.42, 0.42):
        for z in (-0.22, 0.22):
            m.beam(R, (x, 0.05, z), (x, 0.95, z), 0.035, STEEL, 3)
    for h in (0.25, 0.58, 0.9):
        m.box(R, -0.44, h, -0.24, 0.44, h + 0.025, 0.24, STEEL)
        for n in range(2):
            tray(m, -0.2 + 0.41 * n, h + 0.03, 0.0, SIDE + 0.1 * n, h > 0.8)
    k.stop(-0.44, 0.44, -0.24, 0.24, 0, 0.93)
    return k


def strap_chair():
    k = Furnish()
    m = k.m
    slab(m, (-0.28, 0.4, -0.05), (0.56, 0, 0), (0, 0.04, 0.5), (0, 0.08, 0), KHAKI)
    slab(m, (-0.28, 0.45, -0.02), (0.56, 0, 0), (0, 0.85, -0.22), (0, 0.02, 0.08), KHAKI)
    for s in (-0.31, 0.31):
        m.beam(R, (s, 0, 0.4), (s, 0.68, 0.4), 0.05, STEEL, 4)
        m.beam(R, (s, 0, -0.15), (s, 0.68, -0.1), 0.05, STEEL, 4)
        m.beam(R, (s, 0.68, -0.15), (s, 0.68, 0.45), 0.07, PALE, 4, True)
        m.sheet(R, [(s - 0.05, 0.45, 0.25), (s + 0.05, 0.45, 0.25), (s + 0.05, 0.73, 0.2), (s - 0.05, 0.73, 0.2)], WOODEN)
    m.sheet(R, [(-0.3, 0.8, 0.03), (0.3, 0.7, 0.06), (0.3, 0.77, 0.05), (-0.3, 0.87, 0.02)], WOODEN)
    k.stop(-0.34, 0.34, -0.25, 0.48, 0, 0.75)
    return k


def linen_rack():
    k = Furnish()
    m = k.m
    for x in (0, 0.86):
        m.box(R, x, 0, 0, x + 0.04, 1.85, 0.42, IRON, "-y -z")
    for h in (0.15, 0.7, 1.25, 1.8):
        m.box(R, 0.04, h, 0, 0.86, h + 0.03, 0.42, STEEL, "-x +x -z")
        if h < 1.8:
            taper(m, 0.1, h + 0.03, 0.05, 0.45, h + 0.3, 0.38, BLANKETS[int(h * 4) % 5], 0.02)
            taper(m, 0.5, h + 0.03, 0.05, 0.82, h + 0.22, 0.38, PALE, 0.02)
    k.stop(0, 0.9, 0, 0.42, 0, 1.85)
    return k


# --- the rooms ----------------------------------------------------------------------------------

def intake(f, y):
    m, wall = f.m, -plan.A + plan.T
    stamp(f, detector(), 0, y, 3.5)
    m.picture("intake", 0.0, y + 2.46, 0.726, 2.4, 0.3)

    # right: the search counter, and the property store behind it
    f.counter(1.08, 2.0, 1.66, 4.9, y, tint(104, 116, 108))
    m.picture("hazard", 1.07, y + 0.12, 3.45, 2.8, 0.12, "-x")
    top = y + 1.1
    bag(m, 1.37, 4.4, 1.6, KHAKI, top)
    for v, a in ((3.75, 1.5), (3.3, 1.7)):
        tray(m, 1.36, top, v, a)
    shoes(m, 1.36, 2.85, 1.2, WOODEN, top)
    book(m, 1.4, top, 2.35, 1.5, BLUE, 0.26, 0.36, 0.04)
    patch(m, 1.4, top + 0.045, 2.35, 0.22, 0.3, PAPER, 1.5)
    stamp(f, property_store(), -wall, y, 1.9, LEFT)
    for u, v, a in ((2.3, 2.6, 0.5), (2.4, 5.4, 0.2)):    # emptied on the floor
        stamp(f, carton(False), u, y, v, a, tip=1.6 if v < 3 else 0.0)
    m.picture("papers", 2.2, y + 0.012, 3.5, 1.1, 1.4, "+y")
    stamp(f, bin_(), 3.0, y, 5.85)

    # left: the holding bench, the tray table, the height chart and its camera
    stamp(f, bench(1.9), wall, y, 5.0, SIDE)
    f.table(-1.6, 3.5, y, 1.1, 0.6, 0.8, STEEL)
    tub = tint(120, 128, 126)
    for n in range(4):
        with m.at(-1.85, y + 0.8 + 0.05 * n, 3.5, 0.06 * n):
            taper(m, -0.2, 0.0, -0.25, 0.2, 0.05, 0.25, tub, -0.03)
    with m.at(-1.35, y + 0.8, 3.45, 0.4):
        taper(m, -0.14, 0.0, -0.2, 0.14, 0.05, 0.2, tub, -0.03)
        m.beam(R, (-0.05, 0.06, -0.1), (0.05, 0.06, 0.1), 0.025, YELLOW, 3)
    with m.at(wall, y, 0):
        wall_quad(m, 0.005, 0.9, 2.15, 1.75, 2.95, PAPER)
        for n in range(11):
            wall_quad(m, 0.01, 1.0 + 0.1 * n, 1.018 + 0.1 * n, 2.95 - (1.2 if n % 5 == 0 else 0.7), 2.95, BLACK)
        m.picture("hand", 0.014, 1.3, 2.2, 0.2, 0.27, "+x")
    for v in (2.3, 2.45):    # where to put one's feet
        patch(m, -2.85, y + 0.012, v, 0.26, 0.09, YELLOW)
    stamp(f, camera(), -1.42, y, 2.4, LEFT)

    # the fingerprint desk against the corridor wall
    f.table(-2.5, 1.08, y, 1.4, 0.6, 0.76, WOODEN)
    top = y + 0.76
    m.box(R, -3.0, top, 0.86, -2.6, top + 0.3, 1.2, IRON, "-y")
    plate(m, -2.96, top + 0.05, -2.64, top + 0.25, 1.205, tint(60, 78, 74))
    patch(m, -2.35, top + 0.004, 1.2, 0.24, 0.16, BLACK, 0.1)    # the ink pad and a card of prints
    patch(m, -2.05, top + 0.004, 1.2, 0.3, 0.2, PAPER, -0.2)
    for n in range(5):
        patch(m, -2.15 + 0.05 * n, top + 0.006, 1.22 - 0.01 * n, 0.03, 0.045, BLACK, -0.2)
        book(m, -2.1 + 0.01 * n, top + 0.02 * n, 0.92, 0.1 * n, (CARD, KHAKI)[n % 2], 0.3, 0.22, 0.02)
    f.chair(-2.4, 1.7, y, 2.8)
    m.picture("poster_zone", -2.4, y + 1.6, 0.726, 0.45, 0.6)
    m.picture("timetable", -1.75, y + 1.6, 0.726, 0.4, 0.53)
    m.picture("blood", 0.35, y + 0.012, 2.1, 1.1, 1.2, "+y")
    for v in (2.0, 5.0):
        stamp(f, lamp(), 0, y, v)
    for u in (-3.2, 3.2):
        m.beam(R, (u, y + 2.6, 0.72), (u, y + 2.6, 6.25), 0.12, STAIN, 6)


def pipes(f, y, v, down=-4.0):
    f.m.beam(R, (-14.6, y + 2.55, v), (-8.05, y + 2.55, v), 0.12, STAIN, 6)
    f.m.beam(R, (-14.68, y, down), (-14.68, y + 2.78, down), 0.1, STAIN, 6)


def stair_hall(f, y, upper):
    """The halls of the ground floor and of the second floor: below and above the block."""
    m = f.m
    pipes(f, y, -1.3)
    for u in (-12.8, -9.6):
        stamp(f, lamp(1.2, upper and u < -10), u, y, -3.2)
    m.picture("hazard", -11.65, y + 0.013, -4.98, 4.2, 0.14, "+y")
    if not upper:
        stamp(f, locker(4, ajar=2), -7.99, y, -3.7, LEFT)
        stamp(f, stretcher(), -13.55, y, -2.95, 0.12)
        stamp(f, crate(0.7, 0.55, 0.6), -14.35, y, -1.5, 0.05)
        stamp(f, crate(0.5, 0.4, 0.45, CARD), -14.4, y + 0.55, -1.5, 0.3)
        stamp(f, carton(), -13.65, y, -1.42, -0.2)
        stamp(f, mop(), -8.35, y, -1.4, BACK)
        stamp(f, board(1.2), -9.35, y, -1.12, BACK)
        stamp(f, hose(), -14.75, y, -3.45, SIDE)
        bag(m, -9.3, -2.45, 0.9, BLANKETS[2], y)
        f.mark(-9.3, -2.45, y)
        m.picture("papers", -10.9, y + 0.012, -3.0, 1.5, 1.2, "+y")
        m.picture("tag_help", -7.996, y + 1.5, -4.75, 1.6, 0.42, "-x")
        m.picture("blood", -11.4, y + 0.012, -4.4, 0.9, 1.0, "+y")
        return
    # above: the last stand of the wing staff, lockers thrown down toward the stairs
    stamp(f, locker(3, tint(128, 116, 96), 0), -7.99, y, -2.3, LEFT)
    stamp(f, locker(3, tint(112, 128, 130), 1), -13.45, y, -1.35, 0.0, tip=-np.pi / 2)
    stamp(f, crate(0.95, 0.42, 0.8), -14.24, y, -1.6)
    stamp(f, crate(0.7, 0.5, 0.6), -14.33, y, -2.7, 0.1)
    stamp(f, crate(0.55, 0.45, 0.5), -14.35, y + 0.5, -2.7, -0.15)
    stamp(f, seat(), -9.3, y, -3.2, 2.2, tip=-np.pi / 2)
    stamp(f, crate(0.6, 0.5, 0.5), -9.2, y, -1.45)
    for n in range(3):
        cup(m, -9.3 + 0.13 * n, y + 0.5, -1.45 + 0.06 * (n % 2), STEEL, 0.12)
    stamp(f, board(0.9, 0.8, 2), -9.2, y, -1.12, BACK)
    stamp(f, hose(), -14.74, y, -4.4, SIDE)
    m.picture("tag_hear", -7.996, y + 1.55, -4.6, 1.9, 0.48, "-x")
    m.picture("blood", -10.8, y + 0.012, -4.2, 1.1, 1.0, "+y")
    m.picture("papers", -10.9, y + 0.012, -2.4, 1.3, 1.1, "+y")


def dayroom(f, y):
    m, end = f.m, plan.IN_U
    # the block itself: headers over the bars with the cells' numbers, painted lines, pipes and a duct
    for v, u0, way in ((3.65, -end, -1), (-3.65, plan.REAR_EDGES[0] - plan.T, 1)):
        m.box(R, u0, y + 2.4, v - 0.06, end, y + 2.78, v + 0.06, tint(146, 146, 132), "+y +x")
        m.box(R, u0, y + 2.4, v + way * 0.13 - 0.03, end, y + 2.47, v + way * 0.13 + 0.03, IRON, "-x +x")    # the doors' rail
        w = v + way
        m.quad(R, [(u0, y + 0.011, w + 0.05), (end, y + 0.011, w + 0.05), (end, y + 0.011, w - 0.05), (u0, y + 0.011, w - 0.05)], YELLOW)
        m.beam(R, (u0, y + 2.62, v + way * 0.42), (end, y + 2.62, v + way * 0.42), 0.13, STAIN, 6)
    for k, (a, b) in enumerate(zip(plan.CELL_EDGES, plan.CELL_EDGES[1:])):
        digits(m, k + 1, (a + b) / 2, y + 2.51, 3.584, -1)
    for k, (a, b) in enumerate(zip(plan.REAR_EDGES, plan.REAR_EDGES[1:])):
        digits(m, k + 14, (a + b) / 2, y + 2.51, -3.584, 1)
    m.box(R, -9.0, y + 2.4, -0.3, 12.2, y + 2.74, 0.3, tint(140, 146, 142), "+y")
    for u in np.arange(-7.5, 12, 3.8):
        m.box(R, u, y + 2.37, -0.34, u + 0.08, y + 2.78, 0.34, IRON, "+y")
        for v, face in ((0.31, "+z"), (-0.31, "-z")):
            m.picture("vent", u + 1.6, y + 2.56, v, 0.3, 0.26, face)
    for n, u in enumerate((-12.0, -6.4, -1.6, 3.2, 8.0, 12.6)):
        for s in (-1, 1):
            stamp(f, lamp(1.4, (n, s) == (3, 1)), u, y, s * 1.7)
    m.picture("block_a", -end + 0.01, y + 2.55, -1.2, 2.6, 0.33, "+x")

    # the tables, staggered between two lanes along the cells
    t = on(tray)
    tables = [(-6.3, 0.95, 0.3, [(cards, 0.0, 0.0), (on(cup), 0.3, 0.2), (on(cup), -0.3, -0.25, RED)]),
              (-3.3, -0.95, 0.1, [(t, 0.05, 0.28, 0.1), (t, -0.1, -0.27, 3.3), (spill, 0.33, 0.0)]),
              (-0.4, 1.0, -0.2, [(dominoes, 0.05, 0.1), (on(cup), 0.25, -0.25), (on(book), -0.2, -0.25, 0.5, BOOKS[2])]),
              (5.6, 0.95, 0.4, [(t, 0.25, 0.1, 1.4), (cards, -0.15, -0.1, 5), (on(cup), -0.3, 0.25)]),
              (8.4, -1.0, 0.0, [(t, 0.0, 0.27, 0.2), (on(book), 0.25, -0.2, 1.0, BOOKS[3]), (on(book), -0.2, -0.15, 0.3, BOOKS[1]), (on(cup), 0.0, -0.3)])]
    for u, v, yaw, top in tables:
        stamp(f, mess_table(top), u, y, v, yaw)
    stamp(f, mess_table(under=True), 2.6, y, -1.1, 0.5, tip=np.pi / 2)    # torn off its bolts
    for u, v, a in ((1.6, -0.3, 0.4), (2.4, 0.3, 2.0), (3.6, -1.9, 1.2)):
        tray(m, u, y, v, a)
        f.mark(u, v, y)
    m.picture("blood", 3.3, y + 0.012, 0.6, 1.5, 1.4, "+y")
    m.picture("papers", -4.6, y + 0.012, 1.2, 1.5, 1.2, "+y")
    stamp(f, washing(), 10.9, y, 1.2, 1.35)
    stamp(f, bin_(), -8.2, y, -0.9)
    stamp(f, bin_(tint(110, 90, 70)), 7.0, y, -0.4, 0.4, tip=np.pi / 2)
    m.picture("papers", 6.9, y + 0.013, -0.95, 1.0, 0.8, "+y")
    stamp(f, mop(), 0.9, y, 1.9, 0.6)
    bag(m, -1.6, -1.6, 0.5, KHAKI, y)
    f.mark(-1.6, -1.6, y)

    # the guard's end
    stamp(f, guard_post(), end, y, 0.0, LEFT)
    stamp(f, board(0.8), end, y, 1.74, LEFT)

    # the television end: chairs in two rows, phones beside it
    stamp(f, television(), -end, y, 1.4, SIDE)
    for n, (u, v) in enumerate([(-12.4, v) for v in (0.2, 0.95, 1.7)] + [(-11.4, v) for v in (0.1, 0.9, 1.75)]):
        if n in (1, 5):
            stamp(f, seat(), u + 0.2, y, v, 0.8 + n, tip=-np.pi / 2)
        else:
            f.chair(u, v, y, LEFT + 0.25 * np.sin(5 * n), colour=tint(112, 128, 122))
    for n, v in enumerate((-1.65, -0.95)):    # between two windows
        stamp(f, phone(n == 0), -end, y, v, SIDE)

    # the barricade across the stair side, with one way round its end
    stamp(f, mess_table(under=True), -14.0, y, -3.05, 0.0, tip=-np.pi / 2)
    stamp(f, mess_table(under=True), -12.65, y, -3.0, 0.1, tip=-np.pi / 2)
    stamp(f, locker(2, ajar=2), -10.15, y, -2.75, SIDE, tip=-np.pi / 2)
    stamp(f, crate(0.6, 0.5, 0.5), -11.2, y + 0.49, -3.15, 0.25)
    stamp(f, carton(), -10.55, y + 0.49, -3.15, -0.2)
    slab(m, (-13.9, y + 0.02, -2.42), (1.9, 0.1, 0.05), (0.0, 0.7, -0.3), (0, 0.04, 0.1), STRIPE)
    m.beam(R, (-14.6, y + 1.0, -2.95), (-11.3, y + 0.75, -2.9), 0.1, WOODEN, 4, True)
    m.beam(R, (-13.3, y + 0.05, -2.3), (-12.4, y + 1.25, -3.2), 0.09, WOODEN, 4, True)


def stairs_1(f, y):
    m = f.m
    pipes(f, y, -3.9, 2.02)
    stamp(f, board(1.6, 0.95, 4), plan.REAR_EDGES[0] - plan.T, y, -4.75, LEFT)
    m.picture("tag_out", -14.74, y + 1.7, -3.9, 1.7, 0.43, "+x")
    m.picture("hazard", -11.65, y + 0.013, -4.98, 4.2, 0.14, "+y")
    m.picture("blood", -9.0, y + 0.012, -4.4, 0.9, 0.9, "+y")
    m.picture("papers", -12.6, y + 0.012, -4.5, 1.2, 0.8, "+y")
    stamp(f, lamp(1.2), -11.0, y, -4.5)


# --- the solitary row ---------------------------------------------------------------------------

SOLITARY = ("trays", "tally", "words", "torn", "leak", "still")


def solitary(kind, seed):
    """A concrete bed, a steel toilet and a door with a hatch, folded back outside."""
    k, rng, x0 = Furnish(), np.random.default_rng(seed), W - 0.8
    m = k.m
    slab(m, (x0, 0, 0.55), (0.8, 0, 0), (0, 0, 2.05), (0, 0.42, 0), CONCRETE, (1, 3, 4))
    slab(m, (x0 + 0.02, 0.42, 2.25), (0.78, 0, 0), (0, 0.12, 0.3), (0, 0, 0.05), CONCRETE, (1,))    # a cast headrest
    k.stop(x0, W, 0.55, DEEP, 0, 0.52)
    toilet(k)
    m.box(R, 0.0, 0.7, 0.8, 0.36, 0.76, 1.5, CONCRETE, "-x")
    m.box(R, 0.0, 0.0, 1.05, 0.28, 0.7, 1.25, CONCRETE, "-x -y +y")
    k.stop(0, 0.36, 0.8, 1.5, 0, 0.76)
    leaf = Furnish()
    leaf.m.box(R, 0, 0.02, -0.03, 1.06, 2.12, 0.03, IRON, "-y")
    for z, face in ((0.034, "+z"), (-0.034, "-z")):
        leaf.m.picture("door_steel", 0.53, 1.07, z, 1.02, 2.06, face)
    leaf.m.box(R, 0.3, 0.62, -0.09, 0.76, 0.84, -0.034, STEEL, "+z")    # the hatch, its flap down
    leaf.m.box(R, 0.3, 0.6, -0.25, 0.76, 0.62, -0.09, STEEL, "+z")
    for h in (0.45, 1.75):
        leaf.m.box(R, 0.78, h, -0.08, 1.0, h + 0.08, -0.03, PALE, "+z")
    stamp(k, leaf, OPEN, 0, -0.11, (0.02, 0.1, 0.03, 0.14, 0.02, 0.06)[seed])
    k.stop(OPEN, W + 0.02, -0.28, -0.05, 0, 2.12)
    if kind != "torn":
        mattress(m, x0 + 0.05, 0.42, 0.6, W - 0.02, 2.25)
    if kind == "trays":    # fed until nobody came
        for n in range(5):
            tray(m, 0.8 + 0.02 * (n % 3), 0.04 * n, 2.2, 0.1 * n)
        for n in range(2):
            tray(m, 0.7 + 0.25 * n, 0.0, 0.6 + n * 0.55, 1.3 - n)
        blanket(m, x0 + 0.05, 0.42, 0.7, W - 0.02, 1.7, BLANKETS[3])
    elif kind == "tally":
        tally(m, W - 0.006, 2.2, 0.6, 14, 7)
        tally(m, 0.006, 2.2, 0.5, 14, 7)
        blanket(m, x0 + 0.05, 0.42, 0.9, W - 0.02, 1.9, BLANKETS[0])
    elif kind == "words":
        m.picture("tag_hear", W - 0.006, 1.6, 1.3, 2.3, 0.62, "-x")
        m.picture("tag_hear", 0.006, 1.95, 1.3, 1.9, 0.5, "+x")
        m.picture("hand", 1.7, 1.15, DEEP - 0.006, 0.2, 0.27, "-z")
        patch(m, 0.8, 0.012, 1.5, 0.2, 0.28, PAPER, 0.4)
    elif kind == "torn":    # the mattress in pieces on the floor
        with m.at(0.88, 0, 1.2, 0.3):
            slab(m, (-0.3, 0.0, -0.4), (0.6, 0, 0), (0, 0, 0.75), (0, 0.045, 0), STRIPE, (4,))
        for n in range(6):
            puddle(m, rng.uniform(0.5, 1.3), 0.014 + 0.001 * n, rng.uniform(0.3, 2.4), rng.uniform(0.08, 0.18), PALE, n)
        for n in range(5):    # nails down the wall
            wall_quad(m, 0.006, 1.0, 1.9, 0.5 + 0.05 * n, 0.515 + 0.05 * n, PAPER, 0.04)
        m.picture("blood", 1.75, 0.43, 1.3, 0.6, 0.8, "+y")
    elif kind == "leak":
        wall_quad(m, W - 0.006, 0.45, 2.78, 0.9, 1.7, tint(92, 84, 60), 0.15)
        puddle(m, 0.95, 0.012, 1.3, 0.5, WET, 8)
        m.drum(R, 0.85, 1.75, 0, 0.28, 0.12, YELLOW, 8, False, 0.15)
        patch(m, 0.85, 0.24, 1.75, 0.2, 0.2, WET, 0.4)
    else:    # still made, a book on the pillow: let out in time
        blanket(m, x0 + 0.05, 0.42, 0.65, W - 0.02, 1.8, BLANKETS[1])
        taper(m, x0 + 0.15, 0.52, 1.85, W - 0.08, 0.62, 2.2, PALE, 0.05)
        book(m, x0 + 0.4, 0.62, 2.03, 0.4, BOOKS[0])
        for n in range(3):
            book(m, 0.17, 0.76 + 0.036 * n, 1.1, 0.2 * n, BOOKS[n + 1])
        m.picture("poster_missing", 0.006, 1.4, 1.15, 0.2, 0.27, "+x")
    return k


def segregation(f, y):
    m, edges, wall, u0 = f.m, plan.SEG_EDGES, plan.REAR - plan.T, plan.S0 + plan.T
    doors = []
    for n, (a, b) in enumerate(zip(edges, edges[1:])):
        flip = n % 2 == 1    # rear cells are turned half round: x runs toward -u unless mirrored
        at = a + plan.T if flip else b - plan.T
        doors.append((at, at + OPEN) if flip else (at - OPEN, at))
        stamp(f, solitary(SOLITARY[n], n), at, y, -3.65, BACK, flip)
        digits(m, n + 1, (a + b) / 2, y + 2.35, -3.58)
    f.wall((edges[0], -3.65), (plan.IN_U, -3.65), y, doors, colour=tint(150, 146, 130))
    m.picture("segregation", 9.3, y + 2.4, wall - 0.006, 2.8, 0.35, "-z")
    m.quad(R, [(u0, y + 0.011, -2.93), (plan.IN_U, y + 0.011, -2.93), (plan.IN_U, y + 0.011, -3.02), (u0, y + 0.011, -3.02)], YELLOW)
    # the officer's desk at the near end, a food trolley, the restraint chair, a store rack at the far end
    f.table(2.0, -1.42, y, 1.3, 0.56, 0.76, WOODEN)
    top = y + 0.76
    book(m, 1.95, top, -1.42, 0.15, BLUE, 0.3, 0.4, 0.04)
    patch(m, 1.97, top + 0.045, -1.42, 0.2, 0.28, PAPER, 0.15)
    cup(m, 2.45, top, -1.3, RED)
    m.beam(R, (1.55, top, -1.3), (1.6, top + 0.35, -1.35), 0.03, BLACK, 3)
    m.drum(R, 1.62, -1.38, top + 0.28, top + 0.4, 0.11, tint(70, 100, 80), 6, False, 0.04)
    f.chair(1.95, -2.05, y, 0.3)
    stamp(f, board(1.0, 0.8, 6), 2.3, y, wall, BACK)
    stamp(f, food_trolley(), 7.1, y, -1.45, 0.06)
    tray(m, 6.2, y, -2.1, 0.7)
    f.mark(6.2, -2.1, y)
    stamp(f, strap_chair(), 10.6, y, -1.4, BACK)
    m.picture("blood", 10.6, y + 0.012, -2.2, 0.9, 0.8, "+y")
    stamp(f, linen_rack(), plan.IN_U, y, -2.06, LEFT)
    stamp(f, mop(), 12.7, y, -1.4, 2.0)
    m.picture("papers", 3.4, y + 0.012, -2.3, 1.2, 0.9, "+y")
    for u in (3.0, 7.6, 12.2):
        stamp(f, lamp(1.3, u == 7.6), u, y, -2.2)
    m.beam(R, (u0, y + 2.62, -1.3), (plan.IN_U, y + 2.62, -1.3), 0.12, STAIN, 6)


def floor(n):
    """The `Furnish` of storey n (0, 1, 2)."""
    f, y = Furnish(), (plan.L0, plan.L1, plan.L2)[n]
    if n == 1:
        for k, (story, a, b) in enumerate(zip(FRONT_ROW, plan.CELL_EDGES, plan.CELL_EDGES[1:])):
            flip = k % 2 == 1
            stamp(f, cell(story, k), b - plan.T if flip else a + plan.T, y, 3.65, FRONT, flip)
        for k, (story, a, b) in enumerate(zip(REAR_ROW, plan.REAR_EDGES, plan.REAR_EDGES[1:])):
            flip = k % 3 == 1
            stamp(f, cell(story, k + 13), a + plan.T if flip else b - plan.T, y, -3.65, BACK, flip)
        dayroom(f, y)
        stairs_1(f, y)
    else:
        (intake if n == 0 else segregation)(f, y)
        stair_hall(f, y, n == 2)
    return f
