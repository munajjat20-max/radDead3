"""The prison's working rooms: offices, armoury, control, visits, mess, kitchen and store on the ground
floor, infirmary, chapel and library, workshop, laundry and showers on the second, and both corridors.

Pieces are drawn with their front toward +v and turned by `yaw`: pi/2 looks toward +u, pi toward -v.
"""
import numpy as np

from world_kit import DARK, METAL, tint

from .common import Furnish
from .prison_plan import FRONT, IN_U, IN_V, L0, L2, REAR, ROOMS, T

P = "RD_render"
E, S, W = np.pi / 2, np.pi, -np.pi / 2      # which way a piece looks: +u, -v, -u (0: +v)

STEEL, PALE, SHADE = tint(158, 162, 160), tint(186, 188, 182), tint(98, 102, 100)
DESK, PLY, BOARD = tint(150, 122, 90), tint(172, 146, 108), tint(128, 98, 66)
GREEN, BLUE, RED = tint(92, 116, 98), tint(82, 102, 126), tint(150, 52, 42)
OCHRE, CREAM, PAPER = tint(176, 138, 62), tint(190, 182, 156), tint(214, 208, 188)
KHAKI, RUBBER, BLACK = tint(116, 112, 82), (0.13, 0.13, 0.14), (0.05, 0.055, 0.06)
LIT, TILE, GROUT = (1.0, 1.35, 1.1), tint(176, 188, 182), tint(104, 112, 108)
BOOKS = [RED, GREEN, BLUE, OCHRE, CREAM]


class Work(Furnish):
    """`Furnish` with the prison's own pieces."""

    # --- helpers ------------------------------------------------------------------------------

    def put(self, u, v, y, w, d, h, yaw=0.0, stop=True):
        """`with f.put(...)`: draw a piece w x d x h round the origin. Its upright box is the collider, or a mark."""
        c, s = abs(np.cos(yaw)), abs(np.sin(yaw))
        a, b = (w * c + d * s) / 2, (w * s + d * c) / 2
        if stop:
            self.stop(u - a, u + a, v - b, v + b, y, y + h)
        else:
            self.marks.append((u - a, u + a, v - b, v + b, y))
        return self.m.at(u, y, v, yaw)

    def block(self, x, y, z, w, h, d, colour, skip="-y"):
        """A box by the middle of its foot."""
        self.m.box(P, x - w / 2, y, z - d / 2, x + w / 2, y + h, z + d / 2, colour, skip)

    def taper(self, x, y, z, w, h, d, w1, d1, colour, top=True, x1=0.0, z1=0.0):
        """A box whose top is w1 x d1, moved by (x1, z1)."""
        a = [(x + p * w / 2, y, z + q * d / 2) for p, q in ((-1, 1), (1, 1), (1, -1), (-1, -1))]
        b = [(x + x1 + p * w1 / 2, y + h, z + z1 + q * d1 / 2) for p, q in ((-1, 1), (1, 1), (1, -1), (-1, -1))]
        for k in range(4):
            n = (k + 1) % 4
            self.m.quad(P, [a[k], a[n], b[n], b[k]], colour)
        if top:
            self.m.quad(P, b, colour)

    def lean(self, w, h, d, tip, colour, picture=None, x=0.0, y=0.0, z=0.0, back=False):
        """A panel on its lower edge, its top tipped by `tip` toward -z."""
        c, s = np.cos(tip), np.sin(tip)

        def at(p, q, r):
            return x + p, y + q * c + r * s, z - q * s + r * c
        a = w / 2
        faces = [[(-a, 0, d), (a, 0, d), (a, h, d), (-a, h, d)], [(a, 0, d), (a, 0, 0), (a, h, 0), (a, h, d)],
                 [(-a, 0, 0), (-a, 0, d), (-a, h, d), (-a, h, 0)], [(-a, h, d), (a, h, d), (a, h, 0), (-a, h, 0)]]
        for f in faces + ([[(a, 0, 0), (-a, 0, 0), (-a, h, 0), (a, h, 0)]] if back else []):
            self.m.quad(P, [at(*p) for p in f], colour)
        if picture:
            self.m.cell(picture, [at(p, q, d + 0.01) for p, q in ((-a, 0), (a, 0), (a, h), (-a, h))])

    def flat(self, u, v, y, w, d, colour, yaw=0.0):
        """A thin coloured patch lying on something."""
        with self.m.at(u, y, v, yaw):
            self.m.quad(P, [(-w / 2, 0, d / 2), (w / 2, 0, d / 2), (w / 2, 0, -d / 2), (-w / 2, 0, -d / 2)], colour)

    def spill(self, u, v, y, w, d, colour, yaw=0.0):
        """A puddle or a heap swept flat: an uneven round patch."""
        ring = [(np.cos(t) * w / 2 * k, y, -np.sin(t) * d / 2 * k) for t, k in zip(np.arange(8) * np.pi / 4, (1, 0.88, 1.05, 0.85, 0.95, 1.05, 0.84, 0.95))]
        with self.m.at(u, 0, v, yaw):
            for k in (0, 2, 4):
                self.m.quad(P, [ring[0], ring[k + 1], ring[k + 2], ring[(k + 3) % 8]], colour)

    # --- small things on top of others ----------------------------------------------------------

    def sheets(self, u, v, y, n, rng, spread=0.4):
        """Loose papers."""
        for k in range(n):
            self.flat(u + rng.uniform(-spread, spread), v + rng.uniform(-0.6, 0.6) * spread, y + 0.004 + 0.002 * k,
                      0.21, 0.29, [c * rng.uniform(0.75, 1.0) for c in PAPER], rng.uniform(-0.8, 0.8))

    def mug(self, u, v, y, colour=CREAM, r=0.045, h=0.1):
        self.m.drum(P, u, v, y, y + h, r, colour, 6)

    def bottle(self, u, v, y, colour=GREEN, h=0.26, r=0.04):
        self.m.drum(P, u, v, y, y + h * 0.62, r, colour, 6, False)
        self.m.drum(P, u, v, y + h * 0.62, y + h, r, colour, 6, True, r * 0.35)

    def pot(self, u, v, y, r=0.17, h=0.2, colour=STEEL):
        self.m.drum(P, u, v, y, y + h, r, colour, 8, True)
        self.m.beam(P, (u - r - 0.05, y + h * 0.75, v), (u + r + 0.05, y + h * 0.75, v), 0.03, SHADE)

    def books(self, u, v, y, n, rng, yaw=0.0):
        """A small untidy pile."""
        for k in range(n):
            with self.m.at(u, y + 0.045 * k, v, yaw + rng.uniform(-0.5, 0.5)):
                self.block(0, 0, 0, 0.2, 0.045, 0.28, BOOKS[rng.integers(5)])

    def tray(self, u, v, y, yaw, rng, full=True):
        with self.m.at(u, y, v, yaw):
            self.taper(0, 0, 0, 0.36, 0.025, 0.26, 0.4, 0.3, [KHAKI, SHADE, BLUE][rng.integers(3)])
            if full:
                self.taper(-0.08, 0.025, 0.02, 0.09, 0.05, 0.09, 0.15, 0.15, CREAM)
                self.block(0.11, 0.025, -0.06, 0.07, 0.09, 0.07, OCHRE)

    def crt(self, u, v, y, yaw=0.0, lit=False, w=0.46):
        """A tube monitor: a deep tapered case and a set-back screen."""
        with self.m.at(u, y, v, yaw):
            self.block(0, 0, 0.1, w, w * 0.82, 0.16, KHAKI, "-y -z")
            self.taper(0, 0.02, -0.12, w * 0.9, w * 0.72, 0.28, w * 0.7, 0.22, SHADE, True, 0, 0.03)
            h = w * 0.82
            self.m.quad(P, [(-w * 0.4, h * 0.2, 0.185), (w * 0.4, h * 0.2, 0.185), (w * 0.4, h * 0.9, 0.185), (-w * 0.4, h * 0.9, 0.185)], LIT if lit else BLACK)
            if lit:
                for k in (0.35, 0.5, 0.65):
                    self.m.quad(P, [(-w * 0.32, h * k, 0.19), (w * (k - 0.3), h * k, 0.19), (w * (k - 0.3), h * k + 0.03, 0.19), (-w * 0.32, h * k + 0.03, 0.19)], GREEN)

    def box_goods(self, u, v, y, w, d, room, rng, kind):
        """What stands on one shelf (its middle, its size, the height above it), drawn in the shelf's frame."""
        x = u - w / 2 + 0.06
        while x < u + w / 2 - 0.12:
            if kind == "tins" and rng.random() < 0.75:
                r = rng.uniform(0.05, 0.085)
                self.m.drum(P, x + r, v + rng.uniform(-0.05, 0.05), y, y + rng.uniform(0.12, 0.2), r, BOOKS[rng.integers(5)], 6)
                x += 2 * r + rng.uniform(0.01, 0.2)
            elif kind != "tins" and rng.random() < 0.7:
                b = rng.uniform(0.16, 0.36)
                b = min(b, u + w / 2 - x)
                tone = {"boxes": [PLY, BOARD, CREAM, KHAKI], "linen": [PALE, CREAM, BLUE, PALE], "ammo": [KHAKI, GREEN, KHAKI, SHADE]}[kind][rng.integers(4)]
                self.block(x + b / 2, y, v + rng.uniform(-0.03, 0.03), b, min(room - 0.05, rng.uniform(0.12, 0.3)), d * 0.75, tone)
                x += b + rng.uniform(0.02, 0.15)
            else:
                x += rng.uniform(0.15, 0.35)

    # --- furniture --------------------------------------------------------------------------------

    def shelving(self, u, v, y, yaw, w, rng, kind="boxes", d=0.45, h=1.9, shelves=4):
        """Open steel shelves with what is left on them."""
        with self.put(u, v, y, w, d, h, yaw):
            for x in (-w / 2 + 0.02, w / 2 - 0.02):
                for z in (-d / 2 + 0.02, d / 2 - 0.02):
                    self.m.post(P, x, z, 0, h, 0.04, SHADE)
            step = (h - 0.1) / shelves
            for k in range(shelves):
                self.block(0, 0.1 + k * step, 0, w, 0.03, d, STEEL, "")
                self.box_goods(0, 0, 0.13 + k * step, w - 0.08, d, step, rng, kind)

    def cabinet(self, u, v, y, yaw=0.0, opened=None, colour=KHAKI):
        """A filing cabinet of four drawers; `opened` hangs out, stuffed with files."""
        with self.put(u, v, y, 0.47, 0.6, 1.32, yaw):
            self.block(0, 0, 0, 0.47, 1.32, 0.6, colour)
            for k in range(4):
                a = 0.06 + k * 0.315
                if k == opened:
                    self.block(0, a, 0.44, 0.41, 0.27, 0.3, colour, "-z")
                    self.block(-0.03, a + 0.2, 0.43, 0.3, 0.12, 0.2, PAPER)
                else:
                    self.block(0, a, 0.306, 0.41, 0.28, 0.012, [c * 1.15 for c in colour], "-y -z")
                    self.block(0, a + 0.17, 0.325, 0.14, 0.03, 0.03, DARK, "-z")

    def desk(self, u, v, y, yaw=0.0, w=1.4, d=0.7, colour=DESK):
        """A desk seen from the visitor's side (+z), drawers on one pedestal, its sitter at -z."""
        with self.put(u, v, y, w, d, 0.75, yaw):
            self.block(0, 0.71, 0, w, 0.04, d, [c * 1.15 for c in colour], "")
            self.block(w / 2 - 0.24, 0, 0, 0.42, 0.71, d - 0.08, colour, "-y +y")
            self.block(-w / 2 + 0.04, 0, 0, 0.05, 0.71, d - 0.08, colour, "-y +y")
            self.block(-0.2, 0.25, d / 2 - 0.1, w - 0.5, 0.46, 0.03, colour, "+y")
            for k in range(3):
                self.block(w / 2 - 0.24, 0.05 + k * 0.22, -d / 2 + 0.03, 0.36, 0.19, 0.03, [c * 0.8 for c in colour], "+z -y")

    def swivel(self, u, v, y, yaw=0.0, colour=BLUE):
        """An office chair on a star foot; no collider."""
        with self.put(u, v, y, 0.5, 0.5, 0.9, yaw, False):
            for k in range(2):
                a = k * E + 0.4
                self.m.beam(P, (-0.27 * np.cos(a), 0.05, -0.27 * np.sin(a)), (0.27 * np.cos(a), 0.05, 0.27 * np.sin(a)), 0.05, DARK)
            self.m.post(P, 0, 0, 0.05, 0.42, 0.06, DARK)
            self.taper(0, 0.42, 0, 0.42, 0.08, 0.42, 0.48, 0.46, colour)
            self.lean(0.42, 0.5, 0.06, 0.18, colour, None, 0, 0.5, -0.22, True)

    def fallen_chair(self, u, v, y, yaw=0.0, colour=PLY):
        """A chair on its back."""
        with self.put(u, v, y, 0.5, 0.8, 0.4, yaw, False):
            self.block(0, 0, 0.02, 0.4, 0.4, 0.04, colour)
            self.block(0, 0.01, -0.22, 0.4, 0.035, 0.42, colour)
            for x in (-0.17, 0.17):
                for h in (0.03, 0.35):
                    self.m.beam(P, (x, h, 0.04), (x, h, 0.44), 0.035, DARK, 4, True)

    def stool(self, u, v, y, h=0.46, colour=STEEL):
        """A round stool bolted down."""
        self.m.drum(P, u, v, y, y + 0.03, 0.12, SHADE, 6)
        self.m.post(P, u, v, y + 0.03, y + h - 0.04, 0.05, SHADE)
        self.m.drum(P, u, v, y + h - 0.04, y + h, 0.15, colour, 8)
        self.mark(u, v, y, 0.15)

    def closet(self, u, v, y, yaw, n, colour=GREEN, ajar=(), h=1.85, d=0.5):
        """Steel lockers 0.4 wide; the doors in `ajar` stand open on an empty inside."""
        w = 0.4 * n
        with self.put(u, v, y, w, d, h, yaw):
            self.taper(0, h, 0, w, 0.08, d, w, d * 0.6, colour, True, 0, -d * 0.2)
            self.block(0, 0, 0, w, h, d, colour, "-y +y")
            for k in range(n):
                x = -w / 2 + 0.2 + 0.4 * k
                if k in ajar:
                    self.m.quad(P, [(x - 0.17, 0.1, d / 2 + 0.005), (x + 0.17, 0.1, d / 2 + 0.005), (x + 0.17, h - 0.08, d / 2 + 0.005), (x - 0.17, h - 0.08, d / 2 + 0.005)], BLACK)
                    self.block(x, 1.4, d / 2 + 0.008, 0.34, 0.03, 0.01, SHADE)
                    self.m.sheet(P, [(x - 0.17, 0.1, d / 2), (x - 0.3, 0.1, d / 2 + 0.31), (x - 0.3, h - 0.08, d / 2 + 0.31), (x - 0.17, h - 0.08, d / 2)][::-1], colour)
                else:
                    self.block(x, 0.1, d / 2 + 0.01, 0.35, h - 0.18, 0.02, [c * 1.2 for c in colour], "-y -z")
                    self.block(x, h - 0.4, d / 2 + 0.022, 0.2, 0.12, 0.004, SHADE, "-y -z +y -x +x")
                    self.block(x + 0.12, 0.9, d / 2 + 0.03, 0.03, 0.12, 0.02, DARK, "-z")

    def worktop(self, u, v, y, yaw, w, d=0.7, h=0.9, colour=STEEL, shelf=True):
        """A steel worktop on legs, with a shelf under it."""
        with self.put(u, v, y, w, d, h, yaw):
            self.block(0, h - 0.05, 0, w, 0.05, d, colour, "")
            for x in (-w / 2 + 0.05, w / 2 - 0.05):
                for z in (-d / 2 + 0.05, d / 2 - 0.05):
                    self.m.post(P, x, z, 0, h - 0.05, 0.05, SHADE)
            if shelf:
                self.block(0, 0.25, 0, w - 0.1, 0.03, d - 0.1, SHADE, "")

    def cage(self, a, b, y, at, high=2.3):
        """Mesh panels from `a` to `b` (u) at v = `at`, in a steel frame."""
        n = max(1, int(round((b - a) / 1.3)))
        for k in range(n):
            w = (b - a) / n
            self.m.both("fence", a + (k + 0.5) * w, y + high / 2, at, w, high)
        for k in range(n + 1):
            self.m.post(P, a + k * (b - a) / n, at, y, y + high, 0.06, SHADE)
        self.m.beam(P, (a, y + high, at), (b, y + high, at), 0.06, SHADE)
        self.stop(a, b, at - 0.04, at + 0.04, y, y + high)

    def rifle(self, x, y, z, tip=0.12):
        """A rifle leaning back in a rack, seen from the side."""
        self.m.beam(P, (x, y, z), (x, y + 0.3, z - 0.3 * tip), 0.055, BOARD)
        self.m.beam(P, (x, y + 0.3, z - 0.3 * tip), (x, y + 0.62, z - 0.62 * tip), 0.06, DARK)
        self.m.beam(P, (x, y + 0.62, z - 0.62 * tip), (x, y + 1.05, z - 1.05 * tip), 0.022, DARK)
        self.m.beam(P, (x, y + 0.4, z), (x, y + 0.42, z + 0.16), 0.03, DARK)

    def gun_rack(self, u, v, y, yaw, w, left=()):
        """An upright weapon rack with a slot every 0.16 m; `left`: the slots that still hold one."""
        with self.put(u, v, y, w, 0.4, 1.8, yaw):
            self.block(0, 0, -0.17, w, 1.8, 0.05, KHAKI)
            self.block(0, 0, 0.02, w, 0.14, 0.34, SHADE)
            for x in (-w / 2 + 0.02, w / 2 - 0.02):
                self.block(x, 0.14, 0, 0.04, 1.4, 0.36, KHAKI)
            self.block(0, 0.98, 0.0, w, 0.06, 0.08, BOARD)
            for k in range(int(w / 0.16) - 1):
                x = -w / 2 + 0.16 * (k + 1)
                self.block(x, 0.97, 0.05, 0.05, 0.08, 0.05, DARK, "-y -z")
                if k in left:
                    self.rifle(x + 0.06, 0.14, 0.09)

    def mess_table(self, u, v, y, rng, trays=4, long=2.4):
        """A steel table with its benches welded on, along v."""
        with self.put(u, v, y, 1.7, long, 0.76, 0):
            self.block(0, 0.72, 0, 0.78, 0.04, long, STEEL, "")
            for z in (-long * 0.32, long * 0.32):
                self.block(0, 0, z, 0.1, 0.72, 0.1, SHADE, "-y +y")
                self.m.beam(P, (-0.7, 0.2, z), (0.7, 0.2, z), 0.07, SHADE)
                for x in (-0.7, 0.7):
                    self.m.post(P, x, z, 0, 0.42, 0.06, SHADE)
            for x in (-0.7, 0.7):
                self.block(x, 0.42, 0, 0.3, 0.04, long, KHAKI, "")
            for k in range(trays):
                x, z = (-0.2, 0.2)[k % 2] + rng.uniform(-0.05, 0.05), -long / 2 + 0.3 + (k // 2) * 0.6 + rng.uniform(0, 0.25)
                self.tray(x, z, 0.76, E + rng.uniform(-0.4, 0.4), rng, k % 3 != 2)
            self.mug(0.05, long * 0.42, 0.76, BLUE)

    def ward_bed(self, u, v, y, yaw=S, sheet=PALE, straps=False, messy=True):
        """A hospital bed with a raised head end (at -z) and side rails."""
        with self.put(u, v, y, 0.95, 2.1, 0.75, yaw):
            for x in (-0.4, 0.4):
                for z in (-0.85, 0.85):
                    self.m.post(P, x, z, 0.0, 0.45, 0.05, SHADE)
            self.block(0, 0.42, 0, 0.92, 0.06, 2.0, SHADE)
            self.block(0, 0.48, 0.33, 0.86, 0.13, 1.35, sheet)
            self.lean(0.86, 0.68, 0.13, 0.95, sheet, None, 0, 0.48, -0.42)
            self.taper(0, 0.85, -0.78, 0.56, 0.1, 0.34, 0.44, 0.24, PAPER)
            for z, h in ((-1.03, 1.05), (1.03, 0.85)):
                self.block(0, 0.4, z, 0.94, h - 0.4, 0.04, CREAM, "")
            for x in (-0.47, 0.47):
                self.m.beam(P, (x, 0.75, -0.3), (x, 0.75, 0.6), 0.03, STEEL)
                self.m.beam(P, (x, 0.45, 0.15), (x, 0.75, 0.15), 0.03, STEEL)
            if messy:    # the blanket hangs to the floor
                self.m.quad(P, [(-0.44, 0.62, 0.95), (0.44, 0.62, 0.85), (0.44, 0.62, 0.0), (-0.44, 0.62, 0.3)], BLUE)
                self.m.sheet(P, [(0.44, 0.62, 0.85), (0.44, 0.62, 0.0), (0.62, 0.06, 0.15), (0.6, 0.06, 0.75)][::-1], BLUE)
            if straps:
                for z in (-0.1, 0.5):
                    self.block(0, 0.61, z, 0.9, 0.012, 0.07, BOARD)
                self.block(0.52, 0.12, 0.5, 0.012, 0.5, 0.07, BOARD)

    def machine(self, u, v, y, yaw, w, d, h, door_r, opened=False, colour=PALE):
        """A washer or dryer with a round glass door."""
        with self.put(u, v, y, w, d, h, yaw):
            self.block(0, 0, 0, w, h, d - 0.04, colour)
            f, cy = d / 2, h * 0.45
            self.block(0, h - 0.24, f - 0.01, w - 0.06, 0.2, 0.02, SHADE, "-z")
            for k in range(3):
                self.block(-w * 0.32 + k * 0.13, h - 0.17, f + 0.01, 0.06, 0.06, 0.02, (RED, CREAM, GREEN)[k], "-z")
            ring = [(np.sin(t), np.cos(t)) for t in np.arange(8) * np.pi / 4 + np.pi / 8]
            for r, z, tone in ((door_r, f - 0.01, STEEL), (door_r * 0.74, f, BLACK)):
                for k in (0, 2, 4):
                    q = [ring[0], ring[k + 1], ring[k + 2], ring[(k + 3) % 8]]
                    self.m.quad(P, [(a * r, cy + b * r, z) for a, b in q[::-1]], tone)
            if opened:    # the door swung out, a sheet hanging from the drum
                for k in (0, 2, 4):
                    q = [ring[0], ring[k + 1], ring[k + 2], ring[(k + 3) % 8]]
                    self.m.sheet(P, [(-door_r - 0.02 - 0.3 * door_r * (1 + a), cy + b * door_r, f + (1 + a) * door_r * 0.9) for a, b in q], STEEL)
                self.m.sheet(P, [(-0.14, cy - 0.1, f + 0.02), (0.16, cy - 0.1, f + 0.02), (0.22, 0.02, f + 0.24), (-0.2, 0.02, f + 0.3)], CREAM)

    def trolley(self, u, v, y, yaw, rng, piled=True, colour=CREAM):
        """A canvas laundry trolley."""
        with self.put(u, v, y, 0.95, 0.62, 0.85, yaw):
            self.taper(0, 0.18, 0, 0.8, 0.62, 0.48, 0.95, 0.62, colour, False)
            for x in (-0.36, 0.36):
                for z in (-0.2, 0.2):
                    self.block(x, 0, z, 0.05, 0.18, 0.08, DARK, "-y +y")
            self.block(0, 0.62, 0, 0.9, 0.02, 0.56, SHADE)
            if piled:
                for k in range(3):
                    self.taper(-0.26 + 0.26 * k, 0.6, rng.uniform(-0.08, 0.08), 0.4, rng.uniform(0.2, 0.36), 0.44, 0.16, 0.2, [PALE, BLUE, OCHRE][k])

    def extinguisher(self, u, v, y, yaw):
        """On its bracket, 0.15 m deep; no collider."""
        with self.m.at(u, y, v, yaw):
            self.m.drum(P, 0, 0.09, 0.75, 1.2, 0.075, RED, 6)
            self.m.drum(P, 0, 0.09, 1.2, 1.28, 0.05, DARK, 6, True, 0.02)
            self.m.beam(P, (0.03, 1.25, 0.09), (0.11, 0.9, 0.12), 0.025, DARK)
            self.m.picture("hazard", 0, 1.5, 0.012, 0.3, 0.1)
        self.mark(u, v, y, 0.1)

    def notices(self, u, v, y, yaw, names=("timetable", "poster_missing", "poster_evac"), w=1.3):
        """A cork board."""
        with self.m.at(u, y, v, yaw):
            self.block(0, 1.2, 0.012, w, 0.85, 0.024, BOARD, "-z")
            for k, n in enumerate(names):
                self.m.picture(n, (k - (len(names) - 1) / 2) * w / len(names), 1.62 - 0.05 * (k % 2), 0.032, 0.34, 0.46)

    def phone(self, u, v, y, yaw, down=False):
        """A wall telephone in a steel hood; `down`: the receiver dangles."""
        with self.m.at(u, y, v, yaw):
            self.block(0, 1.05, 0.05, 0.28, 0.42, 0.1, SHADE, "-z")
            self.block(0.05, 1.12, 0.102, 0.12, 0.16, 0.01, PALE, "-z")
            for x in (-0.24, 0.24):
                self.block(x, 1.0, 0.12, 0.02, 0.6, 0.24, BLUE, "-z")
            end = 0.45 if down else 1.2
            self.block(-0.09, end, 0.13, 0.05, 0.22, 0.05, BLACK, "")
            self.m.beam(P, (-0.09, 1.1, 0.1), (-0.09, end + 0.02, 0.12), 0.015, DARK)
        self.mark(u, v, y, 0.1)

    def lamp(self, u, v, y, along="x", on=False, loose=False):
        """A strip lamp under the ceiling; `loose`: one end hangs by its cable."""
        a, b = np.array((0.6, 0, 0) if along == "x" else (0, 0, 0.6)), np.array((u, y + 2.7, v))
        drop = np.array((0, -0.5 if loose else 0, 0))
        self.m.beam(P, b - a, b + a + drop, 0.12, PALE, 4, True)
        self.m.beam(P, b - a * 0.9 - (0, 0.075, 0), b + a * 0.9 + drop * 0.95 - (0, 0.075, 0), 0.05, LIT if on else CREAM)
        if loose:
            self.m.beam(P, b + a + (0, 0.08, 0), b + a + drop, 0.015, DARK)

    def pipe(self, a, b, r=0.05, colour=SHADE, sides=6):
        self.m.beam(P, a, b, 2 * r, colour, sides)

    def dado(self, a, b, y, wall, face, colour, h=1.15, y0=0.0):
        """Paint on the lower part of a wall. `wall`: ("x", v) or ("z", u); `face`: the way it looks, +1 or -1."""
        t = wall[1] + face * 0.008
        p = [(a, t), (b, t)] if wall[0] == "x" else [(t, b), (t, a)]
        p = p if face > 0 else p[::-1]
        for lo, hi, c in ((y0, h, colour), (h, h + 0.04, [k * 0.45 for k in colour])):
            self.m.quad(P, [(p[0][0], y + lo, p[0][1]), (p[1][0], y + lo, p[1][1]), (p[1][0], y + hi, p[1][1]), (p[0][0], y + hi, p[0][1])], c)

    def door_down(self, u, v, y, yaw, name="door_steel"):
        """A door torn off its hinges, flat on the floor (one steps on it)."""
        with self.put(u, v, y, 0.95, 2.0, 0.045, yaw, False):
            self.block(0, 0, 0, 0.95, 0.04, 2.0, SHADE)
            self.m.picture(name, 0, 0.044, 0, 0.92, 1.97, "+y")

    def crate(self, u, v, y, w, h, d, colour, yaw=0.0, stop=True):
        """A packed carton with its tape, for the floor."""
        with self.put(u, v, y, w, d, h, yaw, stop):
            self.block(0, 0, 0, w, h, d, colour)
            self.block(0, h, 0, 0.07, 0.004, d, CREAM, "-y -x +x -z +z")
            self.block(0, h * 0.35, d / 2, w * 0.4, h * 0.3, 0.006, PAPER, "-y -z +y -x +x")


# --- ground floor ---------------------------------------------------------------------------------

def corridor(f, y, fronts, rears, signs):
    """What both corridors share: paint, floor lines, pipes, a cable tray, lamps, door signs."""
    a, b, front, rear = -IN_U, IN_U, FRONT - T, REAR + T
    for gaps, at, face in ((fronts, front, -1), (rears, rear, 1)):
        edges = [a] + [e for g in gaps for e in (g[0] - 0.02, g[1] + 0.02)] + [b]
        for lo, hi in zip(edges[::2], edges[1::2]):
            f.dado(lo, hi, y, ("x", at), face, GREEN)
        f.flat((a + b) / 2, at + face * 0.22, y + 0.006, b - a, 0.05, OCHRE)
        for g0, g1 in gaps:    # steel frames
            for e in (g0 - 0.05, g1 + 0.05):
                f.block(e, y, at + face * 0.01, 0.1, 2.2, 0.02, SHADE, "-y +y " + ("+z" if face < 0 else "-z"))
    for v, r, c in ((front - 0.12, 0.06, RED), (front - 0.27, 0.04, STEEL), (rear + 0.12, 0.08, SHADE)):
        f.pipe((a, y + 2.62, v), (b, y + 2.62, v), r, c)
    for u in np.arange(-12.4, 13, 4.96):
        f.block(u, y + 2.7, front - 0.2, 0.05, 0.08, 0.36, DARK, "+y")
    for (name, u, at) in signs:
        face = "-z" if at > 0 else "+z"
        v = front - 0.02 if at > 0 else rear + 0.02
        f.block(u, y + 2.2, v + 0.005 * at, 1.9, 0.26, 0.03, DARK, "+z" if at > 0 else "-z")
        f.m.picture(name, u, y + 2.33, v - 0.02 * at, 1.8, 0.225, face)


def corridor_0(f, y, rng):
    corridor(f, y, [(-11.7, -10.5), (-6.2, -5.0), (-1.0, 1.0), (5.0, 6.2), (10.6, 11.8)],
             [(-12.0, -10.4), (-4.8, -3.2), (1.6, 3.2), (8.2, 9.4), (13.0, 14.2)],
             [("armoury", -5.6, 1), ("intake", 0.0, 1), ("control", 5.6, 1), ("visits", 11.2, 1), ("mess", -4.0, -1), ("mess", 2.4, -1)])
    front, rear = FRONT - T, REAR + T
    for k, u in enumerate((-12.6, -7.6, -2.6, 2.6, 7.4, 12.4)):
        f.lamp(u, -0.2, y, on=k in (1, 4), loose=k == 3)
    with f.put(-8.4, front - 0.16, y, 1.7, 0.3, 0.47, S):    # a waiting bench
        f.block(0, 0.41, 0, 1.7, 0.05, 0.3, PLY, "")
        for x in (-0.65, 0.65):
            f.block(x, 0, 0, 0.06, 0.41, 0.26, SHADE, "-y +y")
        f.sheets(0.3, 0, 0.46, 2, rng, 0.2)
    f.notices(-8.4, front, y, S)
    f.phone(-7.0, rear, y, 0.0, True)
    f.phone(-6.3, rear, y, 0.0)
    f.extinguisher(-2.0, front, y, S)
    with f.put(-0.6, rear + 0.16, y, 0.9, 0.3, 1.5, 0.0):    # a fire hose cabinet
        f.block(0, 0, 0, 0.9, 1.5, 0.3, RED)
        f.block(0, 0.55, 0.16, 0.76, 0.85, 0.02, BLACK, "-z -y")
        f.m.drum(P, 0, 0.12, 0.6, 0.68, 0.0101, RED, 4, False)
        for r, c in ((0.3, CREAM), (0.12, SHADE)):
            f.block(0, 0.97 - r, 0.17 + 0.01 * (r < 0.2), 2 * r, 2 * r, 0.012, c, "-z -y")
    f.door_down(0.1, -0.2, y, E - 0.12)
    f.notices(3.9, front, y, S, ("poster_zone", "timetable"), 1.0)
    with f.put(4.2, rear + 0.17, y, 0.42, 0.32, 0.45, 0.0):    # the mop bucket
        f.taper(0, 0.06, 0, 0.32, 0.32, 0.24, 0.42, 0.32, OCHRE, False)
        f.block(0, 0.28, 0, 0.36, 0.01, 0.28, SHADE)
        f.m.beam(P, (0.06, 0.2, 0.02), (0.3, 1.45, -0.13), 0.03, PLY)
        f.taper(0.05, 0.14, 0.02, 0.2, 0.16, 0.16, 0.1, 0.1, CREAM)
    f.spill(4.75, -0.35, y + 0.008, 1.1, 0.6, [c * 0.5 for c in SHADE], 0.3)
    f.mark(4.75, -0.35, y, 0.3)
    f.extinguisher(9.95, front, y, S)
    with f.put(7.2, rear + 0.17, y, 1.1, 0.33, 0.8, 0.0):    # a tray rack pushed against the wall
        f.block(0, 0.06, 0, 1.1, 0.04, 0.33, STEEL)
        f.block(0, 0.76, 0, 1.1, 0.04, 0.33, STEEL, "")
        for x in (-0.53, 0.53):
            f.block(x, 0.06, 0, 0.03, 0.7, 0.33, SHADE)
        for k in range(4):
            f.block(-0.25 + 0.02 * k, 0.1 + 0.07 * k, 0, 0.42, 0.05, 0.28, KHAKI)
        f.pot(0.25, 0, 0.8, 0.13, 0.18)
    f.notices(8.9, front, y, S, ("poster_strain", "poster_missing", "timetable"))
    with f.put(12.9, front - 0.16, y, 1.1, 0.3, 0.44, S):    # boxes of case files
        for k, h in enumerate((0.28, 0.34, 0.26)):
            f.block(-0.36 + k * 0.36, 0, 0.0, 0.32, h, 0.28, (PLY, BOARD, CREAM)[k])
        f.block(-0.2, 0.28, 0, 0.34, 0.16, 0.26, PLY)
    f.litter(-9.2, -0.3, y, w=1.6, h=1.0)
    f.mark(-9.2, -0.3, y, 0.4)
    f.litter(11.0, -0.3, y, w=1.7, h=1.1)
    f.m.picture("tag_hear", -13.3, y + 1.65, rear + 0.015, 2.0, 0.5)
    f.m.picture("hand", 1.35, y + 1.35, rear + 0.015, 0.22, 0.3)
    f.m.picture("blood", 9.9, y + 0.013, -0.45, 1.0, 0.8, "+y")
    f.m.picture("tag_out", 11.2, y + 1.62, rear + 0.015, 2.2, 0.5)


def admin(f, y, rng):
    f.dado(0.72, IN_V, y, ("z", -IN_U), 1, KHAKI)
    f.dado(0.72, IN_V, y, ("z", ROOMS["admin"][2]), -1, KHAKI)
    for k, v in enumerate((1.0, 1.49, 1.98)):
        f.cabinet(-14.44, v, y, E, (None, 2, None)[k])
    for u, w, tidy in ((-12.9, 1.5, True), (-9.75, 1.5, False)):
        f.desk(u, 3.75, y, S, w, 0.75)
        f.swivel(u + 0.1, 4.55, y, S + (0.3 if tidy else -1.2), GREEN)
        f.sheets(u - 0.35, 3.75, y + 0.75, 5, rng, 0.3)
        f.mug(u - 0.6, 3.95, y + 0.75)
    f.mesh("computer_screen", -12.65, y + 0.75, 3.75, 0.2, 1.0, stop=False)
    f.block(-12.65, y + 0.75, 4.0, 0.42, 0.03, 0.15, KHAKI)
    f.mesh("lamp_table", -10.3, y + 0.75, 3.9, 0, 0.9, (0.7, 0.9, 0.7), False)
    f.books(-9.2, 3.8, y + 0.75, 4, rng)
    f.block(-9.7, y + 0.75, 3.6, 0.24, 0.09, 0.2, BLACK)    # a telephone, off its hook
    f.block(-9.95, y + 0.75, 3.5, 0.2, 0.05, 0.05, DARK)
    # the copier, its lid up
    with f.put(-8.36, 1.55, y, 0.75, 0.65, 1.0, W):
        f.block(0, 0, 0, 0.75, 0.9, 0.65, PALE)
        f.block(0, 0.3, 0.33, 0.6, 0.2, 0.02, SHADE, "-z")
        f.block(-0.2, 0.52, 0.38, 0.3, 0.03, 0.14, PAPER)
        f.block(-0.05, 0.9, 0, 0.58, 0.012, 0.5, BLACK)
        f.lean(0.6, 0.5, 0.05, 0.25, CREAM, None, -0.05, 0.9, -0.28, True)
        f.block(0.3, 0.9, 0.1, 0.1, 0.03, 0.3, GREEN)
    # the safe, forced: its door hangs open
    with f.put(-8.38, 5.8, y, 0.72, 0.7, 1.05, W):
        f.block(0, 0, 0, 0.72, 1.05, 0.7, GREEN, "-y +z")
        for x, h0, w, h in ((-0.32, 0, 0.08, 1.05), (0.32, 0, 0.08, 1.05), (0, 0, 0.56, 0.09), (0, 0.95, 0.56, 0.1)):
            f.block(x, h0, 0.33, w, h, 0.04, GREEN, "-z")
        f.m.quad(P, [(-0.3, 0.05, 0.3), (0.3, 0.05, 0.3), (0.3, 1.0, 0.3), (-0.3, 1.0, 0.3)], BLACK)
        f.block(0, 0.5, 0.31, 0.56, 0.02, 0.02, STEEL)
        f.block(0.36, 0.08, 0.62, 0.09, 0.88, 0.56, [c * 1.2 for c in GREEN], "")
        f.m.beam(P, (0.42, 0.52, 0.5), (0.42, 0.52, 0.72), 0.04, STEEL)
    f.sheets(-9.35, 5.5, y + 0.004, 5, rng, 0.3)
    f.mark(-9.35, 5.5, y, 0.2)
    # low bookcase under the window, files on it
    f.rack(-12.5, 5.92, -10.4, 6.23, y, ["-z"], h=1.15, colour=DESK)
    f.books(-12.1, 6.05, y + 1.15, 3, rng)
    f.crate(-11.3, 6.07, y + 1.15, 0.4, 0.18, 0.26, CREAM, 0.1, False)
    f.mesh("plant", -14.35, y, 5.85, 0.4, 0.85, (0.8, 0.7, 0.5))
    # an overturned cabinet, its files across the floor, and what was burnt in the bin
    with f.put(-12.55, 2.0, y, 1.32, 0.5, 0.6, 0.08):
        f.block(0, 0, 0, 1.3, 0.58, 0.46, KHAKI)
        for k in range(4):
            f.block(-0.48 + 0.32 * k, 0.58, 0, 0.28, 0.012, 0.4, [c * 1.15 for c in KHAKI])
        f.block(0.34, 0.592, 0.0, 0.03, 0.03, 0.14, DARK)
        f.block(-0.8, 0.02, 0.0, 0.3, 0.26, 0.4, SHADE)
    f.litter(-12.0, 2.85, y, w=2.0, h=1.1)
    f.fallen_chair(-10.2, 2.4, y, 0.8)
    with f.put(-8.25, 2.75, y, 0.34, 0.34, 0.45, 0.0):
        f.m.drum(P, 0, 0, 0, 0.42, 0.13, SHADE, 8, False, 0.17)
        f.m.drum(P, 0, 0, 0.3, 0.44, 0.14, BLACK, 6, True, 0.05)
    f.spill(-8.25, 2.75, y + 0.008, 0.9, 0.9, BLACK, 0.5)
    f.notices(-13.3, 0.72, y, 0.0, ("timetable", "poster_strain", "timetable", "poster_missing"), 1.7)
    f.m.picture("star", -9.4, y + 1.75, 0.732, 0.5, 0.5)
    for u in (-12.9, -9.75):
        f.lamp(u, 3.3, y, on=u > -10)


def armory(f, y, rng):
    west, east = -7.87, -3.46
    f.cage(west, -6.35, y, 2.95)
    f.cage(-5.0, east, y, 2.95)
    # the gate, torn out and thrown inside
    f.m.picture("fence", -4.75, y + 0.035, 3.7, 2.1, 1.15, "+y")
    for v in (3.13, 4.27):
        f.m.beam(P, (-5.8, y + 0.02, v), (-3.7, y + 0.02, v), 0.04, SHADE)
    f.mark(-4.75, 3.7, y, 0.5)
    f.gun_rack(west + 0.21, 4.55, y, E, 2.4, (2, 9))
    f.gun_rack(east - 0.21, 5.2, y, W, 1.9, (4,))
    f.shelving(-5.66, 6.0, y, S, 1.3, rng, "ammo", h=1.8)
    # table in the cage's middle: ammunition tins, one tipped out
    f.table(-6.05, 4.6, y, 0.7, 1.1, 0.78, KHAKI)
    for k, (u, v) in enumerate(((-6.2, 4.25), (-5.95, 4.3), (-6.15, 4.9))):
        f.block(u, y + 0.78, v, 0.17, 0.2, 0.3, KHAKI if k else GREEN)
        f.block(u, y + 0.98, v, 0.05, 0.03, 0.18, DARK)
    for _ in range(9):
        f.block(rng.uniform(-6.2, -5.8), y + 0.78, rng.uniform(4.5, 4.75), 0.07, 0.016, 0.018, OCHRE)
    # the sign-out desk against the cage, the ledger open
    f.desk(-7.12, 2.55, y, S, 1.4, 0.66)
    f.flat(-7.2, 2.5, y + 0.756, 0.5, 0.34, PAPER, 0.1)
    f.flat(-7.2, 2.5, y + 0.76, 0.015, 0.34, DARK, 0.1)
    f.mug(-6.65, 2.7, y + 0.75, GREEN)
    f.block(-7.65, y + 0.75, 2.6, 0.2, 0.12, 0.2, BLACK)
    f.fallen_chair(-7.1, 1.65, y, 2.6)
    f.closet(east - 0.26, 1.75, y, W, 4, BLUE, (0, 2))
    # riot shields against the corridor wall, one on the floor, helmets
    for k, u in enumerate((-7.5, -6.72)):
        with f.put(u, 0.95 + 0.04 * k, y, 0.55, 0.34, 1.05, 0.3 * k):
            f.lean(0.52, 1.05, 0.03, 0.2, SHADE, None, 0, 0, 0.05)
            f.lean(0.42, 0.24, 0.012, 0.2, BLACK, None, 0, 0.72, -0.06)
            f.lean(0.4, 0.09, 0.012, 0.2, CREAM, None, 0, 0.42, 0.0)
    with f.put(-4.6, 2.2, y, 0.6, 1.1, 0.04, 0.7, False):
        f.block(0, 0, 0, 0.52, 0.035, 1.05, SHADE)
        f.flat(0, 0.3, 0.04, 0.42, 0.24, BLACK)
    for u, v, h, yaw in ((-5.66, 5.98, 1.41, S + 0.3), (-5.3, 5.98, 1.41, S - 0.3), (-5.15, 1.75, 0.0, 1.0)):
        with f.m.at(u, y + h, v, yaw):
            f.m.drum(P, 0, 0, 0, 0.15, 0.125, BLUE, 8, False, 0.14)
            f.m.drum(P, 0, 0, 0.15, 0.22, 0.14, BLUE, 8, False, 0.1)
            f.m.drum(P, 0, 0, 0.22, 0.25, 0.1, BLUE, 8, True, 0.04)
            f.lean(0.22, 0.15, 0.02, -0.1, BLACK, None, 0, 0.02, 0.105)
    # pistol lockers on the wall over the desk's side
    with f.m.at(west, y + 1.2, 1.7, E):
        f.block(0, 0, 0.09, 0.9, 0.6, 0.18, STEEL, "-z")
        for k in range(9):
            a, b = -0.29 + 0.29 * (k % 3), 0.05 + 0.18 * (k // 3)
            f.block(a, b, 0.185, 0.25, 0.15, 0.012, BLACK if k in (1, 3, 4, 8) else PALE, "-z -y")
    f.litter(-5.7, 3.4, y, w=1.0, h=0.7)
    f.m.picture("blood", -5.7, y + 0.013, 2.4, 0.8, 0.8, "+y")
    f.m.picture("poster_zone", -4.5, y + 1.6, 0.735, 0.4, 0.54)
    f.lamp(-5.7, 1.9, y, on=True)
    f.lamp(-5.7, 4.6, y)


def control(f, y, rng):
    west, east = 3.46, 7.87
    # the watch window over the console, seen from the room and from the corridor
    for v, face, d in ((0.72, "+z", 1), (0.60, "-z", -1)):
        f.block(7.02, y + 0.98, v + 0.02 * d, 1.5, 0.98, 0.04, SHADE, "-z" if d > 0 else "+z")
        f.m.picture("dark", 7.02, y + 1.47, v + 0.045 * d, 1.38, 0.86, face, (1.5, 1.7, 1.7))
        for u in (6.68, 7.36):
            f.m.post(P, u, v + 0.05 * d, y + 1.02, y + 1.92, 0.035, STEEL)
        f.block(7.02, y + 0.94, v + 0.06 * d, 1.56, 0.04, 0.1, STEEL, "")

    def console(u, v, yaw, w):
        with f.put(u, v, y, w, 0.75, 0.95, yaw):
            f.block(0, 0, -0.08, w, 0.72, 0.58, BLUE, "-y +y -z")
            f.taper(0, 0.72, 0, w, 0.2, 0.75, w, 0.3, STEEL, True, 0, -0.22)
    console(7.49, 3.1, W, 3.1)
    console(7.09, 1.1, 0.0, 1.5)
    # buttons on the slope, dials on the panel
    for k in range(14):
        with f.m.at(7.28, y + 0.83, 1.75 + 0.2 * k, W):
            f.block(0, 0, 0.06, 0.07, 0.04, 0.07, (RED, OCHRE, GREEN, CREAM)[k * 5 % 4])
    for k in range(3):
        f.crt(7.6, 2.05 + 0.6 * k, y + 0.92, W + 0.12 * (k - 1), k == 1, 0.52)
        f.crt(7.6, 2.05 + 0.6 * k, y + 1.4, W + 0.12 * (k - 1), False, 0.52)
    f.block(7.62, y + 1.35, 2.65, 0.42, 0.04, 1.9, SHADE, "")
    f.m.picture("panel", 7.855, y + 1.35, 4.25, 0.9, 0.6, "-x")
    f.block(7.35, y + 0.92, 4.35, 0.16, 0.2, 0.3, BLACK)    # the block radio and its microphone
    f.m.beam(P, (7.3, y + 0.86, 4.0), (7.12, y + 1.12, 3.95), 0.02, DARK)
    f.mug(7.18, 1.95, y + 0.76)
    f.mug(6.6, 1.3, y + 0.83, RED)
    f.mug(6.8, 1.35, y + 0.82, CREAM)
    f.swivel(6.55, 3.1, y, E - 0.4, DARK)
    f.fallen_chair(5.6, 3.9, y, 0.5)
    # a map of the block on the west wall, three floors of cells, crosses on some
    with f.m.at(west, y, 2.1, E):
        f.block(0, 1.05, 0.015, 1.5, 1.05, 0.03, CREAM, "-z")
        for row in range(3):
            f.block(0, 1.18 + 0.31 * row, 0.034, 1.36, 0.02, 0.01, DARK, "-z")
            for k in range(9):
                f.block(-0.6 + 0.15 * k, 1.22 + 0.31 * row, 0.034, 0.11, 0.17, 0.008, RED if (k * 7 + row * 4) % 5 == 0 else GREEN, "-z -y -x +x")
        f.block(0, 1.0, 0.05, 1.5, 0.03, 0.08, BOARD, "")
    # the key cabinet, wide open, and most hooks bare
    with f.m.at(west, y, 3.55, E):
        f.block(0, 1.2, 0.05, 0.8, 0.75, 0.1, SHADE, "-z")
        f.block(0, 1.24, 0.102, 0.72, 0.67, 0.004, BLACK, "-z -y")
        f.m.sheet(P, [(0.4, 1.2, 0.1), (0.62, 1.2, 0.8), (0.62, 1.95, 0.8), (0.4, 1.95, 0.1)], STEEL)
        for k in range(15):
            x, h = -0.28 + 0.14 * (k % 5), 1.8 - 0.21 * (k // 5)
            f.block(x, h, 0.115, 0.03, 0.02, 0.02, OCHRE, "-z")
            if k in (2, 6, 13):
                f.block(x, h - 0.1, 0.12, 0.05, 0.1, 0.01, STEEL, "-z")
    for k, (u, v) in enumerate(((4.1, 3.4), (4.3, 3.7), (4.55, 3.35))):
        f.block(u, y, v, 0.05, 0.012, 0.12, OCHRE)
    # someone lived here: a mattress, blankets, tins; a cabinet ready to push across the door
    with f.put(3.92, 5.2, y, 0.86, 1.95, 0.42, 0.0):
        f.block(0, 0, 0, 0.84, 0.22, 1.9, SHADE)
        f.taper(0, 0.22, 0, 0.8, 0.14, 1.88, 0.74, 1.8, CREAM)
        f.taper(0, 0.36, 0.7, 0.55, 0.1, 0.32, 0.42, 0.22, PAPER)
        f.taper(0.05, 0.36, -0.35, 0.82, 0.07, 1.0, 0.6, 0.7, KHAKI)
    f.table(5.67, 5.9, y, 1.1, 0.55, 0.74, DESK)
    f.mesh("coffee_machine", 5.4, y + 0.74, 5.95, S + 0.2, 0.8, stop=False)
    for k in range(3):    # radio chargers, one radio left
        f.block(5.75 + 0.13 * k, y + 0.74, 5.9, 0.1, 0.05, 0.12, BLACK)
    f.block(5.88, y + 0.79, 5.9, 0.06, 0.15, 0.04, SHADE)
    f.m.beam(P, (5.9, y + 0.94, 5.9), (5.9, y + 1.08, 5.9), 0.012, DARK)
    f.cabinet(7.45, 5.9, y, S, 1)
    for u, v in ((4.55, 5.5), (4.62, 5.75), (4.5, 5.95)):
        f.m.drum(P, u, v, y, y + 0.11, 0.045, STEEL, 6)
    f.mark(4.6, 5.7, y, 0.15)
    f.cabinet(3.8, 1.1, y, E)
    f.sheets(5.4, 2.2, y + 0.004, 6, rng, 0.6)
    f.mark(5.4, 2.2, y, 0.3)
    f.notices(4.3, 0.72, y, 0.0, ("timetable", "poster_zone"), 0.9)
    f.lamp(5.6, 2.0, y, on=True)
    f.lamp(5.6, 4.6, y, loose=True)
    f.pipe((7.75, y + 2.65, 0.75), (7.75, y + 2.65, 6.2), 0.06, SHADE)


def visitation(f, y, rng):
    west, east, at = 7.99, IN_U, 3.55
    first, n = 9.55, 5
    w = (east - first) / n
    f.stop(first, east, at - 0.38, at + 0.38, y, y + 2.1)
    f.block((first + east) / 2, y, at, east - first, 0.8, 0.1, BLUE, "-y +y")
    f.block((first + east) / 2, y + 0.8, at, east - first, 0.05, 0.76, PLY, "")
    f.block((first + east) / 2, y + 2.02, at, east - first, 0.12, 0.14, SHADE, "")
    for k in range(n + 1):
        u = first + w * k - (0.03 if k == n else 0) + (0.03 if k == 0 else 0)
        f.block(u, y, at, 0.05, 2.02, 0.76, BLUE, "-y +y")
    for k in range(n):
        u = first + w * (k + 0.5)
        if k == 3:    # one pane was boarded up
            f.m.both("boards_x", u, y + 1.43, at, w - 0.06, 1.16)
        else:
            f.m.both("fence", u, y + 1.43, at, w - 0.06, 1.16)
        f.block(u, y + 0.85, at, w, 0.1, 0.05, SHADE)
        for side in (-1, 1):
            f.stool(u, at + side * 0.72, y)
            hung = (k, side) not in ((1, 1), (2, -1), (4, -1))
            with f.m.at(u + 0.38 * side, y, at + side * 0.1, 0.0 if side > 0 else S):    # a handset on the divider
                f.block(0, 1.15, 0.1, 0.1, 0.24, 0.07, BLACK, "")
                if hung:
                    f.block(-0.02, 1.17, 0.16, 0.05, 0.2, 0.05, SHADE, "")
                else:
                    f.m.beam(P, (0, 1.18, 0.14), (-0.1, 0.62, 0.36), 0.015, DARK)
                    f.block(-0.1, 0.42, 0.36, 0.05, 0.2, 0.05, SHADE, "")
    f.m.picture("hand", first + w * 1.55, y + 1.4, at + 0.02, 0.2, 0.28)
    f.m.picture("poster_missing", first + w * 3.5, y + 1.5, at - 0.03, 0.3, 0.4, "-z")
    # the guard's desk by the way through, a stool behind it, the visitors' book
    f.desk(8.72, 1.1, y, 0.0, 1.35, 0.62)
    f.flat(8.6, 1.1, y + 0.756, 0.42, 0.3, PAPER, 0.2)
    f.mesh("computer_screen", 9.1, y + 0.75, 1.05, 2.7, 0.8, stop=False)
    f.bottle(8.2, 1.0, y + 0.75)
    f.fallen_chair(8.75, 2.2, y, 1.9)
    # children's corner: rug, low table, blocks, a bear's head, drawings on the wall
    f.flat(13.75, 1.75, y + 0.008, 1.8, 1.7, RED, 0.05)
    f.flat(13.75, 1.75, y + 0.012, 1.4, 1.3, OCHRE, 0.05)
    f.table(14.05, 1.35, y, 0.85, 0.6, 0.45, PLY)
    with f.m.at(13.35, y + 0.012, 2.1, -0.5):    # a toy bear, sitting
        fur, pale = tint(134, 98, 70), tint(176, 146, 112)
        f.taper(0, 0, 0, 0.24, 0.24, 0.2, 0.15, 0.14, fur)
        f.m.beam(P, (0, 0.33, -0.08), (0, 0.33, 0.08), 0.21, fur, 8, True)
        f.block(0, 0.27, 0.1, 0.1, 0.08, 0.06, pale, "-z")
        f.block(0, 0.32, 0.132, 0.035, 0.025, 0.01, DARK, "-z")
        for x in (-0.08, 0.08):
            f.block(x, 0, 0.16, 0.09, 0.08, 0.18, fur)
            f.block(x, 0.41, 0, 0.07, 0.06, 0.04, fur)
            f.block(x * 0.55, 0.36, 0.082, 0.025, 0.025, 0.01, BLACK, "-z")
            f.m.beam(P, (x * 1.1, 0.2, 0.02), (x * 1.7, 0.08, 0.1), 0.06, fur, 4, True)
    for k, (u, v, h) in enumerate(((13.8, 1.3, 0.45), (13.9, 1.32, 0.45), (13.85, 1.3, 0.55), (13.5, 1.6, 0.02), (14.3, 2.15, 0.02), (13.2, 1.35, 0.02))):
        f.block(u, y + h, v, 0.1, 0.1, 0.1, BOOKS[k % 5])
    f.sheets(14.2, 1.35, y + 0.45, 3, rng, 0.15)
    for k, c in enumerate((OCHRE, GREEN, BLUE)):
        with f.m.at(13.1 + 0.42 * k, y + 1.35 + 0.08 * (k % 2), 0.73, 0.0):
            f.block(0, 0, 0, 0.32, 0.26, 0.01, PAPER, "-z")
            f.block(-0.06, 0.05, 0.006, 0.08, 0.1, 0.006, c, "-z")
            f.block(0.07, 0.05, 0.006, 0.06, 0.15, 0.006, BOOKS[k], "-z")
    # a vending machine, broken into
    with f.put(12.35, 1.08, y, 0.75, 0.68, 1.8, 0.0):
        f.block(0, 0, 0, 0.75, 1.8, 0.68, RED)
        f.m.picture("goods", -0.08, 1.12, 0.35, 0.5, 1.0)
        f.block(0.27, 0.9, 0.345, 0.12, 0.4, 0.02, BLACK, "-z")
        f.block(-0.08, 0.2, 0.345, 0.5, 0.22, 0.02, BLACK, "-z")
        f.block(0, 1.66, 0.345, 0.65, 0.12, 0.02, CREAM, "-z")
    f.sheets(12.4, 1.75, y + 0.004, 3, rng, 0.25)
    # the prisoners' side: a long bench under the windows, lockers, a bag dropped
    f.bench(11.9, 5.95, y, 3.4, "x", PLY)
    f.closet(8.24, 5.3, y, E, 4, GREEN, (1,))
    with f.put(13.9, 5.2, y, 0.7, 0.4, 0.42, 0.5):
        f.taper(0, 0, 0, 0.65, 0.34, 0.34, 0.55, 0.16, KHAKI)
        f.m.beam(P, (-0.15, 0.34, 0), (0.15, 0.42, 0), 0.03, DARK)
    f.fallen_chair(10.6, 5.0, y, 0.4)
    f.litter(12.4, 4.9, y, w=1.7, h=1.1)
    f.mark(12.4, 4.9, y, 0.4)
    f.m.picture("visits", 11.4, y + 2.45, 0.735, 2.4, 0.3)
    f.notices(8.75, 0.72, y, 0.0, ("poster_evac", "timetable", "poster_strain"), 1.2)
    f.m.picture("tag_help", east - 0.015, y + 1.7, 3.95, 1.3, 0.4, "-x")
    f.dado(0.72, IN_V, y, ("z", west), 1, BLUE)
    for v in (2.0, 5.0):
        f.lamp(10.6, v, y, on=v < 3)
        f.lamp(13.3, v, y)


def cafeteria(f, y, rng):
    west, east, back, wall = -7.87, 5.61, -IN_V, REAR - T
    f.dado(back, wall, y, ("z", west), 1, OCHRE)
    f.dado(west, east, y, ("x", back), 1, OCHRE)
    for a, b in ((west, -4.82), (-3.18, 1.58), (3.22, east)):
        f.dado(a, b, y, ("x", wall), -1, OCHRE)
    for u, trays in ((-6.77, 4), (-4.15, 3), (-1.55, 5), (1.05, 3)):
        f.mess_table(u, -4.8, y, rng, trays)
    # the fifth was thrown on its side as cover, trays and a bench end against it
    with f.put(3.2, -4.75, y, 0.8, 2.4, 1.0, 0.0):
        f.block(0.3, 0, 0, 0.04, 0.78, 2.4, STEEL)
        for z in (-0.77, 0.77):
            f.m.beam(P, (0.28, 0.39, z), (-0.36, 0.39, z), 0.09, SHADE)
            f.m.beam(P, (-0.1, 0.02, z), (-0.1, 0.95, z), 0.06, SHADE)
        f.block(-0.16, 0.0, 0, 0.3, 0.04, 2.4, KHAKI)
        f.block(0.1, 0.9, 0, 0.26, 0.05, 2.4, KHAKI, "")
        f.m.sheet(P, [(0.33, 0.1, 0.9), (0.33, 0.1, 0.3), (0.33, 0.7, 0.4), (0.33, 0.66, 1.0)], CREAM)
    # serving line under the hatch to the kitchen
    with f.put(5.14, -5.1, y, 2.2, 0.9, 1.35, W):
        f.block(0, 0, 0.05, 2.2, 0.86, 0.72, STEEL, "-y +y")
        f.block(0, 0.86, 0.05, 2.26, 0.05, 0.8, PALE, "")
        for k in range(4):    # wells, two with something dried in them
            f.block(-0.78 + 0.52 * k, 0.912, 0.0, 0.44, 0.006, 0.42, BLACK if k % 2 else BOARD)
        for z in (0.33, 0.42):    # the tray slide
            f.m.beam(P, (-1.1, 0.8, z + 0.1), (1.1, 0.8, z + 0.1), 0.03, PALE)
        for x in (-1.05, 0, 1.05):
            f.m.post(P, x, 0.2, 0.9, 1.35, 0.03, SHADE)
        f.m.sheet(P, [(-1.08, 1.12, 0.38), (1.08, 1.12, 0.38), (1.08, 1.35, 0.16), (-1.08, 1.35, 0.16)], STEEL)
        f.m.beam(P, (0.2, 0.93, 0.1), (0.5, 1.1, 0.0), 0.02, DARK)
    f.m.picture("dark", 5.6, y + 1.55, -4.95, 1.75, 0.95, "-x", (1.4, 1.4, 1.4))
    for v in (-5.9, -4.0):
        f.block(5.57, y + 1.0, v, 0.08, 1.1, 0.08, SHADE, "-y +x")
    f.block(5.57, y + 2.0, -4.95, 0.08, 0.1, 1.95, SHADE, "+x")
    f.m.picture("shutter", 5.57, y + 1.84, -4.95, 1.82, 0.42, "-x")
    f.m.picture("mess", 5.585, y + 2.42, -4.95, 2.2, 0.28, "-x")
    # tray trolley, bins, menu board
    with f.put(-0.6, wall - 0.34, y, 0.95, 0.6, 1.5, S + 0.06):
        for x in (-0.44, 0.44):
            f.block(x, 0.1, 0, 0.03, 1.4, 0.55, SHADE, "")
        for k in range(5):
            f.block(0, 0.16 + 0.28 * k, 0, 0.86, 0.02, 0.5, STEEL, "")
            if k != 3:
                f.block(0.03 * k - 0.05, 0.18 + 0.28 * k, 0.02, 0.4, 0.05 + 0.03 * (k % 3), 0.32, KHAKI)
    for u in (-2.5, -1.85):
        with f.put(u, wall - 0.3, y, 0.5, 0.5, 0.8, 0.0):
            f.m.drum(P, 0, 0, 0, 0.75, 0.2, SHADE, 8, False, 0.25)
            f.m.drum(P, 0, 0, 0.62, 0.82, 0.22, KHAKI, 6, True, 0.1)
    f.m.picture("poster_strain", 0.7, y + 1.65, wall - 0.012, 0.5, 0.66, "-z")
    f.m.picture("timetable", 1.25, y + 1.65, wall - 0.012, 0.42, 0.56, "-z")
    f.m.picture("tag_hear", west + 0.015, y + 1.75, -3.7, 3.2, 0.8, "+x")
    # what was dropped on the way out
    for u, v, t in ((-2.8, -2.6, 0.4), (-3.4, -2.2, 1.2), (0.4, -2.9, 2.0), (3.6, -2.5, 0.8)):
        f.tray(u, v, y, t, rng, False)
        f.spill(u + 0.3, v - 0.12, y + 0.008, 0.35, 0.25, BOARD, t)
        f.mug(u - 0.3, v + 0.12, y)
    f.mark(-3.1, -2.4, y, 0.3)
    f.mark(3.6, -2.5, y, 0.25)
    f.mark(0.4, -2.9, y, 0.25)
    f.fallen_chair(-6.7, -2.2, y, 0.6)
    f.litter(-6.2, -2.7, y, w=1.6, h=1.1)
    f.m.picture("blood", 1.8, y + 0.013, -2.1, 1.1, 1.0, "+y")
    for k, u in enumerate((-6.0, -2.8, 0.4, 3.6)):
        f.lamp(u, -4.0, y, on=k == 2, loose=k == 1)
    f.block(-1.2, y + 2.45, -2.0, 11.0, 0.3, 0.45, SHADE, "+y")    # the air duct
    for u in (-5.0, -1.2, 2.6):
        f.m.picture("vent", u, y + 2.6, -2.235, 0.5, 0.24, "-z")


def kitchen(f, y, rng):
    west, east, back, wall = 5.73, 12.41, -IN_V, REAR - T
    f.dado(west, east, y, ("x", back), 1, TILE, 1.3)
    f.dado(back, wall, y, ("z", east), -1, TILE, 1.9)
    f.dado(back, -3.42, y, ("z", west), 1, TILE, 0.95)
    # hatch side: a counter, plates and a stack of trays
    f.worktop(6.07, -5.1, y, E, 2.2, 0.66)
    f.m.picture("dark", 5.74, y + 1.45, -4.95, 1.75, 0.75, "+x", (1.4, 1.4, 1.4))
    f.block(5.77, y + 1.86, -4.95, 0.06, 0.08, 1.9, SHADE, "-x")
    for k in range(5):
        f.block(6.05 + 0.01 * k, y + 0.9 + 0.035 * k, -4.35, 0.32, 0.025, 0.44, KHAKI)
    f.m.drum(P, 6.05, -5.0, y + 0.9, y + 1.06, 0.12, PAPER, 8)
    f.m.drum(P, 6.1, -5.35, y + 0.9, y + 0.98, 0.12, PAPER, 8)
    f.pot(6.05, -5.8, y + 0.9, 0.16, 0.26)
    f.crate(6.1, -4.8, y + 0.28, 0.4, 0.3, 0.6, PLY, 0.0, False)
    # range with two ovens under the hood
    with f.put(8.35, -5.82, y, 1.9, 0.82, 0.95, 0.0):
        f.block(0, 0.08, 0, 1.9, 0.82, 0.8, STEEL)
        f.block(0, 0, -0.05, 1.8, 0.08, 0.66, BLACK, "-y +y")
        f.block(0, 0.905, 0, 1.8, 0.02, 0.7, BLACK)
        for k in range(6):
            f.m.drum(P, -0.6 + 0.6 * (k % 3), -0.17 + 0.36 * (k // 3), 0.92, 0.95, 0.12, SHADE, 6)
        for x in (-0.47, 0.47):
            f.block(x, 0.16, 0.41, 0.8, 0.5, 0.03, SHADE, "-z")
            f.block(x, 0.24, 0.43, 0.5, 0.28, 0.012, BLACK, "-z")
            f.m.beam(P, (x - 0.32, 0.61, 0.46), (x + 0.32, 0.61, 0.46), 0.03, PALE)
        for k in range(6):
            f.block(-0.7 + 0.28 * k, 0.74, 0.42, 0.06, 0.06, 0.05, DARK, "-z")
    f.pot(7.75, -5.65, y + 0.95, 0.2, 0.3)
    f.pot(8.95, -6.0, y + 0.95, 0.17, 0.2)
    f.m.drum(P, 8.35, -5.62, y + 0.95, y + 1.0, 0.13, BLACK, 8, True, 0.17)
    f.m.beam(P, (8.35, y + 0.99, -5.5), (8.5, y + 1.02, -5.15), 0.03, BLACK)
    f.taper(8.35, y + 1.95, -5.75, 2.2, 0.45, 1.0, 0.7, 0.5, PALE, False, 0, -0.2)
    for z in (-5.25,):
        f.block(8.35, y + 1.88, z, 2.2, 0.08, 0.03, SHADE, "")
    f.block(8.35, y + 2.4, -5.95, 0.6, 0.4, 0.45, STEEL, "-y +y")
    # sinks along the rest of the back wall
    with f.put(10.95, -5.9, y, 2.8, 0.68, 0.9, 0.0):
        f.block(0, 0.4, 0, 2.8, 0.45, 0.66, STEEL, "+y")
        f.block(0, 0.85, 0, 2.8, 0.05, 0.68, PALE, "")
        for x in (-1.3, 0, 1.3):
            f.m.post(P, x, 0.28, 0, 0.4, 0.05, SHADE)
        for x in (-0.95, -0.2):
            f.block(x, 0.902, 0.02, 0.6, 0.006, 0.46, BLACK)
            f.block(x, 0.905, 0.02, 0.5, 0.006, 0.36, SHADE)
            f.m.beam(P, (x, 0.9, -0.28), (x, 1.2, -0.28), 0.035, PALE)
            f.m.beam(P, (x, 1.19, -0.29), (x, 1.13, -0.02), 0.035, PALE)
    for k in range(4):    # plates left to dry, dirty ones beside
        with f.m.at(11.45 + 0.08 * k, y + 0.9, -5.95, E):
            f.lean(0.24, 0.24, 0.015, 0.25, PAPER, back=True)
    f.pot(12.05, -5.85, y + 0.9, 0.17, 0.16)
    # the island: boards, knives, a meal half made; pots on the rail above
    f.worktop(9.0, -3.7, y, 0.0, 2.4, 0.9)
    f.block(8.3, y + 0.9, -3.65, 0.5, 0.03, 0.32, PLY)
    f.m.beam(P, (8.15, y + 0.945, -3.6), (8.45, y + 0.945, -3.72), 0.025, PALE)
    for k in range(4):
        f.m.drum(P, 8.75 + 0.1 * k, -3.55 - 0.1 * (k % 2), y + 0.9, y + 0.97, 0.045, (OCHRE, RED)[k % 2], 6, True, 0.02)
    f.m.drum(P, 9.6, -3.75, y + 0.9, y + 1.02, 0.1, PALE, 8, True, 0.18)
    f.bottle(9.95, -3.5, y + 0.9)
    f.bottle(9.95, -3.85, y + 0.9, OCHRE, 0.2)
    f.crate(8.4, -3.7, y + 0.28, 0.5, 0.3, 0.5, CREAM, 0.1, False)
    f.m.drum(P, 9.4, -3.7, y + 0.28, y + 0.6, 0.2, STEEL, 8)
    f.m.beam(P, (7.95, y + 2.05, -3.7), (10.05, y + 2.05, -3.7), 0.04, SHADE)
    for u in (8.0, 10.0):
        f.m.beam(P, (u, y + 2.05, -3.7), (u, y + 2.78, -3.7), 0.025, SHADE)
    for k, u in enumerate((8.25, 8.6, 9.05, 9.5)):
        f.m.beam(P, (u, y + 2.05, -3.7), (u, y + 1.88, -3.7), 0.02, DARK)
        r = 0.1 + 0.03 * (k % 3)
        f.m.drum(P, u, -3.7, y + 1.88 - 0.12, y + 1.88, r, (STEEL, SHADE, BOARD)[k % 3], 8)
        f.m.drum(P, u, -3.7, y + 1.88 - 0.12, y + 1.88, -r * 0.94, BLACK, 8, False)
    # the fridge, open and empty, and a rack of tins on the east wall
    with f.put(12.03, -1.9, y, 1.1, 0.72, 1.95, W):
        f.block(0, 0, 0, 1.1, 1.95, 0.7, PALE)
        f.block(-0.28, 0.12, 0.355, 0.5, 1.72, 0.03, STEEL, "-z")
        f.block(-0.08, 0.9, 0.39, 0.04, 0.4, 0.03, DARK, "-z")
        f.block(0.28, 0.12, 0.352, 0.5, 1.72, 0.004, BLACK, "-z -y")
        for h in (0.6, 1.05, 1.5):
            f.block(0.28, h, 0.36, 0.48, 0.02, 0.01, STEEL, "-z")
        f.block(0.55, 0.12, 0.6, 0.05, 1.72, 0.48, STEEL, "")
        f.bottle(0.2, 0.33, 1.07, PAPER, 0.2, 0.035)
    f.shelving(12.17, -3.75, y, W, 1.5, rng, "tins")
    # by the corridor: bins, a mop, sacks
    with f.put(7.3, wall - 0.3, y, 0.55, 0.5, 0.75, 0.0):
        f.m.drum(P, 0, 0, 0, 0.72, 0.21, GREEN, 8, False, 0.25)
        f.m.drum(P, 0, 0, 0.6, 0.8, 0.22, BLACK, 6, True, 0.08)
    f.table(10.35, wall - 0.36, y, 1.0, 0.6, 0.8, STEEL)
    f.mesh("microwave", 10.2, y + 0.8, wall - 0.36, S + 0.15, 1.0, (0.9, 0.9, 0.85), False)
    f.fallen_chair(7.3, -2.6, y, 2.2)
    f.spill(10.9, -4.8, y + 0.008, 1.2, 0.7, [c * 0.45 for c in SHADE], 0.2)
    f.flat(9.0, -4.85, y + 0.01, 0.4, 0.4, BLACK)
    f.m.picture("blood", 10.9, y + 0.014, -2.7, 0.9, 0.8, "+y")
    f.mark(10.9, -2.7, y, 0.2)
    for u, v in ((7.6, -4.6), (7.25, -4.2), (7.9, -4.75)):
        f.m.drum(P, u, v, y, y + 0.05, 0.13, PAPER, 6)
    f.extinguisher(6.9, wall, y, S)
    f.m.picture("poster_strain", 11.6, y + 1.65, wall - 0.012, 0.4, 0.54, "-z")
    f.lamp(7.4, -2.6, y)
    f.lamp(10.6, -2.6, y, on=True)
    f.pipe((west + 0.1, y + 2.6, back + 0.15), (east - 0.1, y + 2.6, back + 0.15), 0.06, SHADE)


def pantry(f, y, rng):
    west, east, back, wall = 12.53, IN_U, -IN_V, REAR - T
    f.shelving(west + 0.24, -5.35, y, E, 1.7, rng, "tins")
    f.shelving(west + 0.24, -3.55, y, E, 1.7, rng, "boxes")
    # sacks, one slit and running out
    with f.put(east - 0.27, -5.6, y, 1.2, 0.5, 0.75, E):
        for k, (x, h) in enumerate(((-0.3, 0), (0.3, 0), (-0.28, 0.24), (0.3, 0.24), (0.0, 0.48))):
            f.taper(x, h, 0, 0.56, 0.24, 0.46, 0.44, 0.34, (CREAM, PLY, CREAM, KHAKI, CREAM)[k])
    f.m.drum(P, 14.0, -4.95, y, y + 0.045, 0.32, PAPER, 8, True, 0.05)
    f.mark(14.0, -4.95, y, 0.2)
    # the cold store door between the side windows
    with f.m.at(east, y, -3.82, W):
        f.block(0, 0, 0.05, 1.3, 2.15, 0.1, SHADE, "-y -z")
        f.block(0, 0.08, 0.13, 1.05, 1.95, 0.08, PALE, "-y -z")
        f.m.beam(P, (0.35, 1.0, 0.22), (0.35, 1.45, 0.22), 0.05, DARK)
        for h in (0.4, 1.6):
            f.block(-0.52, h, 0.18, 0.2, 0.12, 0.03, STEEL, "-z")
        f.m.picture("hazard", 0, 1.75, 0.175, 0.8, 0.16)
    f.stop(east - 0.17, east, -4.47, -3.17, y, y + 2.15)
    f.spill(14.2, -3.8, y + 0.008, 0.6, 1.0, [c * 0.5 for c in SHADE], 0.1)
    f.m.picture("tag_dead", east - 0.2, y + 1.25, -3.82, 0.95, 0.26, "-x")
    f.crate(east - 0.27, -2.55, y, 0.6, 0.42, 0.48, PLY, E)
    f.crate(east - 0.27, -2.55, y + 0.42, 0.46, 0.3, 0.4, BOARD, E + 0.2)
    f.mesh("carton_open", 13.0, y, -2.1, 1.2, 0.8, stop=False)
    for u, v in ((13.5, -2.7), (13.62, -3.05), (13.35, -4.2)):
        f.m.drum(P, u, v, y, y + 0.12, 0.05, RED, 6)
    f.lamp(13.6, -3.6, y, "z", on=True)


# --- second floor ---------------------------------------------------------------------------------

def corridor_2(f, y, rng):
    corridor(f, y, [(-10.6, -9.4), (-1.7, -0.5), (8.4, 9.6)], [(-12.0, -10.4), (-4.0, -2.8), (4.2, 5.4)],
             [("infirmary", -10.0, 1), ("chapel", -1.1, 1), ("workshops", 9.0, 1), ("segregation", 4.8, -1)])
    front, rear = FRONT - T, REAR + T
    for k, u in enumerate((-12.6, -7.6, -2.6, 2.6, 7.4, 12.4)):
        f.lamp(u, -0.2, y, on=k in (0, 3), loose=k == 4)
    # a stretcher left by the infirmary
    with f.put(-7.6, front - 0.18, y, 1.9, 0.34, 0.75, S):
        f.block(0, 0.6, 0, 1.9, 0.09, 0.34, CREAM, "")
        for a, b in ((-0.8, -0.3), (0.3, 0.8)):
            f.m.beam(P, (a, 0.05, 0.12), (b, 0.6, 0.12), 0.035, STEEL)
            f.m.beam(P, (b, 0.05, 0.12), (a, 0.6, 0.12), 0.035, STEEL)
        f.taper(-0.7, 0.69, 0, 0.36, 0.09, 0.3, 0.26, 0.2, PAPER)
        f.m.sheet(P, [(0.1, 0.25, 0.19), (0.75, 0.32, 0.19), (0.75, 0.7, 0.17), (0.1, 0.7, 0.17)], BLUE)
    f.m.picture("blood", -8.9, y + 0.013, -0.35, 0.9, 0.8, "+y")
    f.mark(-8.9, -0.35, y, 0.25)
    f.m.picture("cross_red", -8.8, y + 1.7, front - 0.012, 0.42, 0.42, "-z")
    f.phone(-6.0, rear, y, 0.0)
    f.notices(-4.6, front, y, S, ("poster_missing", "poster_missing", "timetable"))
    f.extinguisher(-2.3, front, y, S)
    # linen on its way to the laundry
    with f.put(-1.9, rear + 0.17, y, 0.9, 0.33, 0.6, 0.0):
        f.taper(-0.2, 0, 0, 0.5, 0.4, 0.33, 0.3, 0.2, CREAM)
        f.taper(0.25, 0, 0, 0.42, 0.55, 0.33, 0.14, 0.12, BLUE)
    f.door_down(1.1, -0.2, y, E + 0.1, "door_wood")
    f.notices(3.2, front, y, S, ("poster_evac", "poster_zone"), 1.0)
    with f.put(2.6, rear + 0.17, y, 1.2, 0.33, 1.25, 0.0):    # a bookcase dragged out of the library
        f.block(0, 0, 0, 1.2, 1.25, 0.33, BOARD)
        f.m.picture("bookcase", 0, 0.63, 0.175, 1.1, 1.12)
        f.books(0.2, 0, 1.25, 2, rng)
    f.extinguisher(6.6, rear, y, 0.0)
    # timber for barricades by the workshop
    with f.put(11.3, front - 0.15, y, 2.2, 0.3, 0.44, S):
        for k in range(5):
            f.block(0.05 * (k % 3), 0.086 * k, 0.02 * (k % 2), 2.0, 0.07, 0.26 - 0.02 * k, (PLY, BOARD, DESK)[k % 3])
    with f.put(7.2, front - 0.17, y, 0.5, 0.33, 0.62, S):
        f.m.drum(P, 0, 0, 0, 0.6, 0.13, SHADE, 8, False, 0.165)
        f.m.drum(P, 0, 0, 0.5, 0.66, 0.15, CREAM, 6, True, 0.05)
    f.phone(12.9, rear, y, 0.0, True)
    f.litter(-4.6, -0.4, y, w=1.6, h=1.0)
    f.mark(-4.6, -0.4, y, 0.4)
    f.litter(9.9, -0.35, y, w=1.6, h=1.0)
    f.m.picture("tag_out", 9.3, y + 1.65, rear + 0.015, 2.4, 0.55)
    f.m.picture("arrow", -13.4, y + 1.6, rear + 0.015, 0.3, 0.6)
    f.m.picture("lockdown", 13.2, y + 2.3, front - 0.02, 1.9, 0.24, "-z")
    f.m.picture("hand", 6.1, y + 1.3, front - 0.012, 0.22, 0.3, "-z")


def infirmary(f, y, rng):
    west, east, wall = -IN_U, -5.73, 0.72
    f.dado(wall, IN_V, y, ("z", west), 1, TILE, 1.25)
    f.dado(west, east, y, ("x", IN_V), -1, TILE, 1.25)
    f.dado(wall, IN_V, y, ("z", east), -1, TILE, 1.25)
    for k, u in enumerate((-13.92, -11.6, -9.3)):
        f.ward_bed(u, 5.17, y, S, (PALE, CREAM, PALE)[k], k == 1, k != 1)
        with f.put(u - 0.665, 5.98, y, 0.36, 0.42, 0.7, S):    # the bedside cupboard
            f.block(0, 0, 0, 0.36, 0.68, 0.42, CREAM)
            f.block(0, 0.4, 0.215, 0.3, 0.22, 0.012, PALE, "-z")
            f.block(0, 0.06, 0.215, 0.3, 0.3, 0.012, PALE, "-z")
        f.mug(u - 0.65, 5.9, y + 0.68, (BLUE, CREAM, GREEN)[k])
        f.bottle(u - 0.74, 6.05, y + 0.68, OCHRE, 0.16, 0.03)
        # chart at the foot
        f.block(u, y + 0.5, 4.1, 0.24, 0.32, 0.015, PAPER, "+z")
    f.m.picture("blood", -11.6, y + 0.625, 4.85, 0.7, 0.7, "+y")
    for u, v in ((-13.2, 5.9), (-10.95, 5.75)):
        f.m.drum(P, u, v, y, y + 0.04, 0.2, SHADE, 6)
        f.drip(u, v, y)
        f.m.beam(P, (u, y + 1.45, v), (u - 0.25, y + 0.75, v - 0.35), 0.012, CREAM)
        f.mark(u, v, y, 0.1)
    for u, v0 in ((-12.72, 4.1), (-10.42, 4.9)):    # curtains on ceiling rails, one half torn down
        f.m.beam(P, (u, y + 2.15, 3.9), (u, y + 2.15, 6.2), 0.03, STEEL)
        n = 6
        for k in range(n):    # folds
            a, b = v0 + (6.15 - v0) * k / n, v0 + (6.15 - v0) * (k + 1) / n
            s, t = (0.05, -0.05) if k % 2 else (-0.05, 0.05)
            drop = 0.35 + (0.5 if u > -11 and k == 0 else 0)
            f.m.sheet(P, [(u + s, y + drop, a), (u + t, y + 0.35, b), (u + t * 0.5, y + 2.12, b), (u + s * 0.5, y + 2.12, a)], GREEN)
        f.mark(u, 5.2, y, 0.1)
    # medicine cabinets on the east wall, looted, and the basin
    for v, bare in ((3.95, False), (4.9, True)):
        with f.put(east - 0.23, v, y, 0.9, 0.44, 1.8, W):
            f.block(0, 0, 0, 0.9, 1.8, 0.42, PALE)
            f.block(0, 0.06, 0.215, 0.82, 0.62, 0.012, STEEL, "-z")
            f.block(0, 0.74, 0.212, 0.82, 1.0, 0.006, BLACK, "-z")
            for h in (1.02, 1.36):
                f.block(0, h, 0.222, 0.82, 0.02, 0.02, STEEL, "-z")
            for k in range(2 if bare else 7):
                f.block(-0.32 + 0.21 * (k % 4), 0.76 + 0.28 * (k % 3) + 0.0, 0.225, 0.07, 0.13, 0.02, (OCHRE, PAPER, GREEN)[k % 3], "-z")
            if bare:
                f.m.sheet(P, [(-0.42, 0.74, 0.22), (-0.56, 0.74, 0.62), (-0.56, 1.74, 0.62), (-0.42, 1.74, 0.22)][::-1], STEEL)
            f.m.picture("cross_red", 0.25, 0.38, 0.23, 0.26, 0.26)
    for k in range(7):    # what fell out
        f.bottle(rng.uniform(-6.9, -6.4), rng.uniform(4.3, 5.5), y, (OCHRE, PAPER, GREEN)[k % 3], 0.13, 0.03)
    f.mark(-6.6, 4.9, y, 0.2)
    f.mesh("basin", east - 0.27, y, 2.7, W, 1.0, (0.9, 0.95, 0.95))
    f.block(east - 0.02, y + 1.3, 2.7, 0.03, 0.55, 0.45, STEEL, "+x")
    # exam couch along the corridor wall under the big lamp
    with f.put(-7.5, 1.1, y, 1.95, 0.68, 0.72, 0.0):
        f.block(0, 0, 0, 1.5, 0.5, 0.5, STEEL, "-y +y")
        f.block(0.3, 0.5, 0, 1.3, 0.14, 0.66, GREEN)
        with f.m.at(-0.33, 0.5, 0, E):
            f.lean(0.66, 0.65, 0.14, 1.0, GREEN)
        f.block(0.35, 0.64, 0, 1.1, 0.008, 0.5, PAPER)
    f.m.beam(P, (-7.4, y + 2.78, 1.4), (-7.4, y + 2.2, 1.4), 0.05, STEEL)
    f.m.drum(P, -7.4, 1.4, y + 2.02, y + 2.2, 0.3, PALE, 8, True, 0.1)
    f.flat(-7.4, 1.4, y + 2.021, 0.1, 0.1, LIT)
    # the doctor's desk and records in the west corner
    f.desk(-13.3, 1.95, y, 0.0, 1.4, 0.7, CREAM)
    f.swivel(-13.4, 1.15, y, 0.3, GREEN)
    f.sheets(-13.4, 2.0, y + 0.75, 5, rng, 0.35)
    f.mesh("lamp_table", -12.8, y + 0.75, 1.9, 0, 0.8, (0.8, 0.9, 0.8), False)
    f.m.drum(P, -13.8, 2.1, y + 0.75, y + 0.93, 0.05, CREAM, 6)
    f.cabinet(-14.44, 3.1, y, E, 3, CREAM)
    f.notices(-13.4, wall, y, 0.0, ("poster_strain", "timetable", "poster_strain"))
    # a wheelchair in the way
    with f.put(-11.1, 2.75, y, 0.62, 0.75, 0.9, 2.3, False):
        for x in (-0.28, 0.28):
            ring = [(0.29 + 0.29 * np.sin(t), 0.29 * np.cos(t)) for t in np.arange(8) * np.pi / 4]
            for k in range(8):
                (a, b), (c, d) = ring[k], ring[(k + 1) % 8]
                f.m.beam(P, (x, a, b - 0.08), (x, c, d - 0.08), 0.03, DARK, 4)
            f.m.beam(P, (x * 0.85, 0.48, -0.25), (x * 0.85, 0.92, -0.32), 0.035, STEEL)
            f.m.beam(P, (x * 0.85, 0.66, -0.25), (x * 0.85, 0.66, 0.2), 0.035, DARK)
            f.m.beam(P, (x * 0.7, 0.46, 0.2), (x * 0.7, 0.1, 0.42), 0.03, STEEL)
            f.block(x * 0.5, 0.08, 0.44, 0.14, 0.02, 0.16, SHADE, "")
        f.block(0, 0.45, 0, 0.44, 0.04, 0.44, BLUE, "")
        f.m.sheet(P, [(-0.23, 0.5, -0.25), (0.23, 0.5, -0.25), (0.23, 0.88, -0.31), (-0.23, 0.88, -0.31)], BLUE)
    # a dressing trolley tipped over, a mattress someone slept on
    with f.put(-8.0, 3.1, y, 0.75, 0.5, 0.5, 0.25):
        f.block(-0.3, 0, 0, 0.03, 0.5, 0.45, STEEL, "")
        f.block(0.25, 0, 0, 0.03, 0.5, 0.45, STEEL, "")
        for h in (0.02, 0.46):
            for z in (-0.2, 0.2):
                f.m.beam(P, (-0.38, h, z), (0.38, h, z), 0.03, SHADE)
    f.sheets(-8.4, 3.6, y + 0.004, 6, rng, 0.45)
    f.litter(-9.6, 2.6, y, w=1.7, h=1.1)
    f.m.picture("infirmary", -10.0, y + 2.45, wall + 0.012, 2.0, 0.25)
    f.lamp(-12.8, 3.3, y)
    f.lamp(-9.2, 3.3, y, on=True)
    f.pipe((west + 0.05, y + 2.62, 0.9), (east - 0.05, y + 2.62, 0.9), 0.06, STEEL)


def library(f, y, rng):
    west, east, wall = -5.61, 3.34, 0.72
    # --- the chapel end: cross, altar, lectern, four pews
    f.block(-5.58, y + 0.02, 3.5, 0.04, 2.5, 2.2, tint(116, 60, 50), "-x -y")    # a hanging behind the cross
    f.block(-5.53, y + 1.15, 3.5, 0.06, 1.3, 0.13, PLY, "-x")
    f.block(-5.53, y + 1.95, 3.5, 0.06, 0.13, 0.75, PLY, "-x")
    with f.put(-5.3, 3.5, y, 1.3, 0.46, 0.92, E):
        f.block(0, 0, 0, 1.1, 0.86, 0.4, BOARD)
        f.block(0, 0.86, 0, 1.3, 0.06, 0.46, PLY, "")
        f.m.sheet(P, [(-0.22, 0.45, 0.235), (0.22, 0.45, 0.235), (0.22, 0.925, 0.235), (-0.22, 0.925, 0.235)], PAPER)
        f.flat(0, 0, 0.925, 0.44, 0.46, PAPER)
        for x, h in ((-0.52, 0.22), (-0.42, 0.12), (0.45, 0.18), (0.54, 0.08)):
            f.m.drum(P, x, 0.02, 0.92, 0.92 + h, 0.03, CREAM, 6)
    with f.put(-5.25, 1.65, y, 0.5, 0.42, 1.2, E):
        f.block(0, 0, 0, 0.4, 0.05, 0.36, BOARD)
        f.taper(0, 0.05, 0, 0.2, 0.95, 0.2, 0.3, 0.26, BOARD, False)
        f.lean(0.5, 0.4, 0.04, 1.1, PLY, None, 0, 1.0, 0.18, True)
        f.lean(0.4, 0.28, 0.02, 1.1, PAPER, None, 0, 1.05, 0.14)
    for k, (u, v) in enumerate(((-4.0, 1.95), (-4.0, 5.1), (-2.7, 5.1), (-2.7, 2.35))):
        n = 2.0 if k < 3 else 1.5
        v, n = (v, n) if k < 3 else (2.2, 1.5)
        with f.put(u, v, y, n, 0.46, 0.92, W):
            f.block(0, 0.4, 0.02, n - 0.08, 0.05, 0.4, PLY, "")
            f.lean(n - 0.08, 0.5, 0.04, 0.16, PLY, None, 0, 0.42, -0.17, True)
            for x in (-n / 2 + 0.03, n / 2 - 0.03):
                f.block(x, 0, 0, 0.06, 0.62, 0.44, BOARD)
        f.books(u, v + 0.3 * (-1) ** k, y + 0.45, 1, rng)
    f.m.picture("poster_missing", west + 0.012, y + 1.6, 5.35, 0.36, 0.48, "+x")    # the wall of the lost
    for k in range(6):
        f.m.picture("poster_missing", west + 0.013, y + 1.35 + 0.42 * (k % 2), 4.9 + 0.33 * (k // 2) + 0.05 * (k % 2), 0.24, 0.32, "+x")
    for u, v in ((-5.35, 5.0), (-5.42, 5.25), (-5.3, 5.5), (-5.42, 5.7)):
        f.m.drum(P, u, v, y, y + 0.05 + 0.1 * (v % 0.5), 0.03, CREAM, 6)
    # --- the library end
    for v in (1.75, 3.25, 5.45):
        f.rack(east - 0.34, v - 0.72, east - 0.01, v + 0.72, y, ["-x"], h=2.0, colour=BOARD)
    f.rack(0.85, 3.55, 1.25, 6.2, y, ["+x", "-x"], h=1.9, colour=BOARD)
    # a case toppled against the wall row, its books in a heap
    with f.put(2.5, 4.35, y, 0.5, 0.9, 0.95, 0.0):
        with f.m.at(0.2, 0, 0, W):
            f.block(0, 0, 0, 0.8, 0.9, 0.34, BOARD)
            f.m.picture("bookcase", 0, 0.45, 0.18, 0.74, 0.8)
    for k in range(16):
        with f.m.at(rng.uniform(1.6, 2.2), y, rng.uniform(3.5, 5.2), rng.uniform(0, 6)):
            f.block(0, 0, 0, 0.18, 0.04, 0.25, BOOKS[k % 5])
    f.mark(1.9, 4.4, y, 0.3)
    # the counter by the door
    with f.put(1.15, 1.35, y, 1.7, 0.6, 1.0, 0.0):
        f.block(0, 0, 0, 1.6, 0.95, 0.5, DESK, "-y +y")
        f.block(0, 0.95, 0, 1.7, 0.05, 0.6, PLY, "")
        for x in (-0.5, 0, 0.5):
            f.block(x, 0.15, 0.256, 0.4, 0.65, 0.012, BOARD, "-z")
    f.books(0.6, 1.35, y + 1.0, 5, rng)
    f.books(1.05, 1.4, y + 1.0, 2, rng)
    f.flat(1.5, 1.35, y + 1.005, 0.4, 0.3, PAPER, 0.2)
    f.mesh("lamp_table", 1.85, y + 1.0, 1.3, 0, 0.75, (0.7, 0.9, 0.7), False)
    # reading table: a chess game stopped halfway
    f.table(-0.85, 4.7, y, 1.5, 0.85, 0.75, PLY)
    f.flat(-0.95, 4.7, y + 0.755, 0.44, 0.44, CREAM, 0.1)
    for k in range(8):
        f.flat(-0.95 + 0.11 * (k % 4 - 1.5), 4.7 + 0.11 * (2 * (k // 4) - 1 + 0.5 * (k % 2)), y + 0.759, 0.055, 0.055, DARK, 0.1)
    for k in range(8):
        f.m.drum(P, -1.13 + 0.12 * (k % 4), 4.55 + 0.25 * (k // 4) + 0.03 * (k % 3), y + 0.76, y + 0.84, 0.018, DARK if k < 4 else PAPER, 4, True, 0.008)
    f.books(-0.35, 4.85, y + 0.75, 3, rng)
    f.mug(-1.45, 4.95, y + 0.75, BLUE)
    f.chair(-0.95, 3.98, y, 0.15, colour=PLY)
    f.chair(-0.9, 5.45, y, S, colour=PLY)
    f.fallen_chair(-0.35, 2.75, y, 0.9)
    f.sheets(-0.2, 3.1, y + 0.004, 5, rng, 0.5)
    f.m.picture("tag_hear", 1.15, y + 1.85, wall + 0.012, 1.9, 0.48)
    f.m.picture("timetable", -2.4, y + 1.6, wall + 0.012, 0.36, 0.48)
    f.lamp(-3.4, 3.5, y)
    f.lamp(-0.8, 3.4, y, on=True)
    f.lamp(2.1, 3.0, y, "z")


def workshop(f, y, rng):
    west, east, wall = 3.46, IN_U, 0.72
    f.dado(wall, IN_V, y, ("z", west), 1, GREEN)

    def bench(u, v, yaw, w):
        with f.put(u, v, y, w, 0.72, 0.9, yaw):
            f.block(0, 0.82, 0, w, 0.08, 0.72, PLY, "")
            for x in (-w / 2 + 0.08, w / 2 - 0.08):
                for z in (-0.28, 0.28):
                    f.m.post(P, x, z, 0, 0.82, 0.1, BOARD)
            f.block(0, 0.2, 0, w - 0.1, 0.04, 0.6, BOARD, "")
            x = -w / 2 + 0.3    # the vice at the front edge
            f.block(x, 0.9, 0.24, 0.16, 0.12, 0.14, BLUE)
            f.block(x, 0.88, 0.4, 0.18, 0.15, 0.05, BLUE, "")
            f.m.beam(P, (x, 0.95, 0.3), (x, 0.95, 0.52), 0.03, STEEL)
            f.m.beam(P, (x - 0.1, 0.95, 0.52), (x + 0.1, 0.95, 0.52), 0.02, STEEL)

    def tools(u, n, skipped):
        """A shadow board between two windows: painted outlines, tools on only some."""
        with f.m.at(u, y, IN_V, S):
            f.block(0, 1.2, 0.015, 1.25, 0.85, 0.03, CREAM, "-z")
            for k in range(n):
                x, h = -0.5 + 0.2 * (k % 6), 1.3 + 0.42 * (k // 6)
                gone = k in skipped
                z, tone = (0.032, RED) if gone else (0.05, STEEL)
                kind = k % 3
                f.block(x, h, z, 0.03, 0.26, 0.004 if gone else 0.03, tone if gone else BOARD, "-z")
                if kind == 0:
                    f.block(x, h + 0.24, z, 0.14, 0.06, 0.004 if gone else 0.04, tone, "-z")
                elif kind == 1:
                    f.block(x, h + 0.14, z, 0.07, 0.18, 0.004 if gone else 0.02, tone, "-z")
    bench(4.75, 5.85, S, 2.4)
    bench(7.95, 5.85, S, 2.0)
    tools(5.67, 11, (1, 3, 4, 6, 9))
    tools(7.93, 12, (0, 2, 5, 6, 7, 10))
    f.mesh("toolbox", 4.4, y + 0.9, 5.85, S + 0.2, 1.0, (0.9, 0.8, 0.8), False)
    for u, v, t in ((5.1, 5.8, 0.4), (5.4, 5.9, -0.5), (7.6, 5.8, 0.9)):
        with f.m.at(u, y + 0.9, v, t):
            f.block(0, 0, 0, 0.03, 0.03, 0.3, BOARD)
            f.block(0, 0, -0.15, 0.13, 0.04, 0.05, STEEL)
    for k in range(3):
        f.m.drum(P, 8.4 + 0.14 * k, 5.95, y + 0.9, y + 1.02, 0.05, (RED, STEEL, OCHRE)[k], 6)
    # drill press
    with f.put(10.2, 5.88, y, 0.55, 0.65, 1.75, S):
        f.block(0, 0, 0, 0.5, 0.06, 0.62, SHADE)
        f.m.drum(P, 0, -0.18, 0.06, 1.55, 0.05, STEEL, 6, False)
        f.block(0, 0.85, 0.08, 0.36, 0.05, 0.36, SHADE, "")
        f.taper(0, 1.35, 0.02, 0.28, 0.38, 0.6, 0.22, 0.45, GREEN)
        f.m.drum(P, 0, 0.18, 1.1, 1.35, 0.025, STEEL, 6, False, 0.05)
        f.m.beam(P, (0.14, 1.42, 0.12), (0.3, 1.25, 0.32), 0.025, DARK)
        f.block(0, 0.9, 0.12, 0.3, 0.04, 0.12, PLY)
    # bandsaw
    with f.put(12.45, 5.8, y, 0.85, 0.75, 1.85, S):
        f.block(-0.05, 0, -0.05, 0.6, 0.75, 0.5, GREEN)
        f.block(0.0, 0.8, 0.05, 0.8, 0.05, 0.62, STEEL, "")
        f.block(-0.3, 0.75, -0.05, 0.14, 0.65, 0.3, GREEN, "-y +y")
        f.m.beam(P, (-0.08, 1.52, -0.2), (-0.08, 1.52, 0.1), 0.66, GREEN, 8, True)    # the wheel's round cover
        f.m.beam(P, (-0.08, 1.52, 0.1), (-0.08, 1.52, 0.14), 0.2, SHADE, 6, True)
        f.block(0.18, 0.85, 0.0, 0.015, 0.5, 0.03, PALE, "-y +y")
        f.block(0.05, 0.852, 0.2, 0.4, 0.05, 0.12, PLY)
    # timber rack on the east wall
    with f.put(east - 0.33, 2.95, y, 3.2, 0.62, 1.3, W):
        for x in (-1.35, 0, 1.35):
            f.m.post(P, x, -0.27, 0, 1.3, 0.07, SHADE, True)
            for h in (0.08, 0.5, 0.92):
                f.m.beam(P, (x, h, -0.27), (x, h + 0.04, 0.3), 0.05, SHADE)
        for k, (h, n) in enumerate(((0.12, 5), (0.54, 3), (0.96, 2))):
            for i in range(n):
                f.block(rng.uniform(-0.15, 0.15), h + 0.02 * (i % 2), -0.2 + 0.11 * i, rng.uniform(2.3, 3.0), 0.06, 0.1, (PLY, BOARD, DESK)[(i + k) % 3])
    # a barricade panel half nailed together on trestles, in the middle of the floor
    with f.put(11.7, 2.95, y, 1.9, 1.15, 0.85, 0.0):
        for x in (-0.65, 0.65):
            f.m.beam(P, (x, 0.72, -0.45), (x, 0.72, 0.45), 0.08, BOARD)
            for z in (-0.4, 0.4):
                f.m.beam(P, (x, 0.72, z), (x + 0.18, 0, z), 0.05, BOARD)
                f.m.beam(P, (x, 0.72, z), (x - 0.18, 0, z), 0.05, BOARD)
        for k in range(4):
            f.block(rng.uniform(-0.08, 0.08), 0.76, -0.42 + 0.27 * k, 1.75, 0.04, 0.2, (PLY, DESK, BOARD, PLY)[k], "")
        for x in (-0.5, 0.35):
            f.block(x, 0.8, -0.1, 0.12, 0.04, 1.05, DESK)
        f.m.beam(P, (0.6, 0.83, 0.1), (0.75, 0.83, 0.38), 0.03, BOARD)
        f.block(0.6, 0.8, 0.08, 0.14, 0.05, 0.05, STEEL)
    # an assembly table with stools, chair legs and a clamp: what they made here
    f.table(6.2, 3.0, y, 1.9, 0.9, 0.78, DESK)
    for k in range(5):
        with f.m.at(5.7 + 0.13 * k, y + 0.78, 3.0 + 0.05 * (k % 2), 0.1 * k - 0.2):
            f.block(0, 0, 0, 0.05, 0.05, 0.5, PLY)
    f.lean(0.4, 0.4, 0.04, 0.0, PLY, None, 6.75, y + 0.78, 3.1, True)
    f.block(6.75, y + 0.78, 2.9, 0.4, 0.04, 0.4, PLY)
    f.m.drum(P, 6.4, 2.75, y + 0.78, y + 0.9, 0.05, CREAM, 6)
    f.stool(5.6, 2.2, y, 0.5, PLY)
    f.stool(6.9, 3.85, y, 0.5, PLY)
    f.fallen_chair(7.9, 3.4, y, 2.0)
    # tool store, steel sheets, an oil drum
    f.closet(west + 0.26, 2.1, y, E, 4, RED, (3,))
    with f.put(5.2, 0.98, y, 1.7, 0.4, 1.25, 0.0):
        for k in range(3):
            f.lean(1.6 - 0.25 * k, 1.25 - 0.12 * k, 0.03, 0.14, (PLY, BOARD, STEEL)[k], None, 0.08 * k, 0, 0.0 + 0.07 * k)
    with f.put(11.1, 1.08, y, 0.62, 0.62, 0.88, 0.0):
        f.m.drum(P, 0, 0, 0, 0.88, 0.29, RED, 10)
        f.m.drum(P, 0, 0, 0.42, 0.46, 0.305, SHADE, 10, False)
    f.mesh("pallet", 12.7, y, 1.35, 0.0, 0.8, (0.9, 0.9, 0.9), False)
    f.crate(12.7, 1.35, y + 0.17, 0.75, 0.45, 0.6, PLY, 0.1, False)
    f.stop(12.2, 13.2, 0.8, 1.9, y, y + 0.6)
    f.mesh("bin", 13.9, y, 5.8, S)
    # shavings, papers, a sign
    for u, v, w in ((11.0, 4.3, 1.0), (12.4, 4.7, 0.7), (10.0, 5.1, 0.5), (6.2, 4.3, 0.8)):
        f.spill(u, v, y + 0.008, w, w * 0.7, [c * 0.55 for c in PLY], u)
        f.mark(u, v, y, 0.2)
    f.sheets(9.2, 3.1, y + 0.004, 5, rng, 0.5)
    f.mark(9.2, 3.1, y, 0.25)
    f.m.picture("tag_out", 7.4, y + 1.7, wall + 0.012, 1.7, 0.42)
    f.m.picture("workshops", 10.8, y + 2.4, wall + 0.012, 2.4, 0.3)
    f.notices(12.7, wall, y, 0.0, ("timetable", "poster_evac"), 1.0)
    for k, u in enumerate((5.6, 8.9, 12.2)):
        f.lamp(u, 3.4, y, on=k == 1, loose=k == 2)
    f.block(9.1, y + 2.45, 4.7, 11.0, 0.3, 0.4, SHADE, "+y")


def laundry(f, y, rng):
    west, east, back, wall, part = -7.87, 1.07, -IN_V, REAR - T, -5.1
    # --- showers behind a tiled screen: three stalls on the west wall
    f.dado(back, wall, y, ("z", west), 1, TILE, 2.1)
    f.dado(west, part, y, ("x", back), 1, TILE, 1.3)
    f.flat((west + part) / 2, (back + wall) / 2, y + 0.006, part - west, wall - back, GROUT)
    for i in range(6):    # floor tiles
        for k in range(5 if i < 5 else 0):
            f.flat(west + 0.275 + 0.55 * i, back + 0.51 + 1.02 * k, y + 0.009, 0.52, 0.98, [c * (0.8 + 0.16 * ((i * 3 + k * 5) % 3) / 2) for c in TILE])
    f.block(part, y, -4.75, 0.12, 1.9, 3.0, TILE, "-y")
    f.stop(part - 0.06, part + 0.06, back, -3.25, y, y + 1.9)
    for k in range(4):
        v = back + 0.05 + 1.1 * k
        if k:
            f.block(west + 0.55, y + 0.3, v, 1.1, 1.4, 0.06, TILE, "")
            f.m.post(P, west + 1.05, v, y, y + 0.3, 0.05, STEEL)
            f.stop(west, west + 1.1, v - 0.03, v + 0.03, y, y + 1.7)
        if k < 3:
            c = v + 0.55
            f.m.beam(P, (west + 0.04, y + 0.95, c), (west + 0.04, y + 2.15, c), 0.03, STEEL)
            f.m.beam(P, (west + 0.04, y + 2.14, c), (west + 0.3, y + 2.08, c), 0.03, STEEL)
            f.m.drum(P, west + 0.32, c, y + 2.0, y + 2.08, 0.08, STEEL, 6, True, 0.03)
            f.block(west + 0.05, y + 1.0, c, 0.06, 0.08, 0.16, SHADE, "-x")
            f.flat(west + 0.6, c, y + 0.012, 0.18, 0.18, BLACK, 0.78)
    f.m.sheet(P, [(west + 1.12, y + 0.35, back + 0.1), (west + 1.16, y + 0.35, back + 0.95), (west + 1.12, y + 1.75, back + 0.95), (west + 1.12, y + 1.75, back + 0.1)], CREAM)
    f.spill(-6.1, -4.6, y + 0.014, 1.0, 1.4, [c * 0.8 for c in GROUT], 0.3)
    f.mark(-6.1, -4.6, y, 0.2)
    with f.put(-5.42, -4.6, y, 1.5, 0.32, 0.47, W):    # bench with towels
        f.block(0, 0.42, 0, 1.5, 0.05, 0.32, PLY, "")
        for x in (-0.6, 0.6):
            f.block(x, 0, 0, 0.06, 0.42, 0.28, SHADE, "-y +y")
        f.taper(-0.3, 0.47, 0, 0.36, 0.12, 0.26, 0.3, 0.2, BLUE)
    f.m.picture("hand", part - 0.07, y + 1.3, -3.5, 0.2, 0.28, "-x")
    f.m.picture("blood", -6.9, y + 0.02, -3.6, 0.8, 0.8, "+y")
    # --- the laundry: washers under the windows, dryers on the east wall
    for k in range(3):
        f.machine(-4.45 + 1.08 * k, back + 0.5, y, 0.0, 1.04, 0.98, 1.3, 0.33, k == 1)
        f.pipe((-4.45 + 1.08 * k, y + 1.3, back + 0.12), (-4.45 + 1.08 * k, y + 2.5, back + 0.12), 0.035, SHADE)
    f.pipe((part, y + 2.5, back + 0.12), (east, y + 2.5, back + 0.12), 0.05, SHADE)
    for k in range(2):
        f.machine(east - 0.52, -3.95 + 1.06 * k, y, W, 1.04, 1.02, 1.9, 0.38, k == 0, STEEL)
        f.m.drum(P, east - 0.6, -3.95 + 1.06 * k, y + 1.9, y + 2.78, 0.14, SHADE, 6, False)
    f.shelving(east - 0.27, -5.38, y, W, 1.65, rng, "linen", 0.5, 1.3, 3)
    # folding table with piles, sheets on the lines, trolleys
    f.worktop(-2.35, -3.6, y, 0.0, 1.9, 0.9, 0.85, PLY)
    for k, (u, n) in enumerate(((-2.95, 4), (-2.5, 6), (-2.0, 3))):
        for i in range(n):
            f.block(u + 0.01 * (i % 2), y + 0.85 + 0.05 * i, -3.6 + 0.12 * (k % 2), 0.36, 0.045, 0.3, (PALE, BLUE, CREAM)[(k + i // 3) % 3])
    f.m.sheet(P, [(-1.75, y + 0.35, -3.13), (-1.5, y + 0.3, -3.13), (-1.45, y + 0.86, -3.16), (-1.8, y + 0.86, -3.16)], PALE)
    for v in (-4.45, -2.2):
        f.m.beam(P, (part, y + 2.2, v), (east - (1.05 if v < -3 else 0), y + 2.2, v), 0.012, CREAM)
    for k, (u, v, w, low, c) in enumerate(((-4.4, -4.45, 0.9, 1.2, PALE), (-1.2, -4.45, 0.8, 1.35, CREAM), (-0.45, -4.45, 0.4, 1.6, OCHRE),
                                           (-4.45, -2.2, 0.5, 1.5, OCHRE), (-1.9, -2.2, 0.9, 1.3, PALE), (-1.05, -2.2, 0.45, 1.55, OCHRE), (-0.4, -2.2, 0.45, 1.5, BLUE))):
        a, b, t = u - w / 2, u + w / 2, 0.04 * (-1) ** k
        f.m.sheet(P, [(a, y + low, v + t), (b, y + low + 0.06, v - t), (b, y + 2.2, v), (a, y + 2.2, v)], c)
    f.trolley(0.5, -1.47, y, 0.0, rng)
    f.trolley(-4.55, -3.4, y, E + 0.15, rng, False)
    # detergent, a spill, a pile on the floor
    for k in range(3):
        f.m.drum(P, -1.35 + 0.02 * k, -5.95 + 0.3 * k, y, y + 0.35, 0.12, (BLUE, CREAM, BLUE)[k], 6)
    f.stop(-1.5, -1.2, -6.2, -5.2, y, y + 0.42)
    f.taper(-0.9, y, -4.6, 0.8, 0.16, 0.6, 0.3, 0.2, PALE)
    f.taper(-1.25, y, -4.45, 0.5, 0.12, 0.4, 0.2, 0.15, OCHRE)
    f.mark(-1.0, -4.5, y, 0.3)
    f.spill(-3.4, -4.7, y + 0.008, 1.1, 0.6, [c * 0.5 for c in SHADE], 0.15)
    f.extinguisher(-4.5, wall, y, S)
    f.notices(-1.4, wall, y, S, ("timetable", "poster_zone"), 1.0)
    f.lamp(-6.4, -3.4, y)
    f.lamp(-3.0, -3.0, y, on=True)
    f.lamp(-0.6, -3.0, y)


FLOORS = {0: (L0, (corridor_0, admin, armory, control, visitation, cafeteria, kitchen, pantry)),
          2: (L2, (corridor_2, infirmary, library, workshop, laundry))}


def floor(n):
    """The furniture of storey `n` in the rooms marked S, or None."""
    if n not in FLOORS:
        return None
    f = Work()
    y, rooms = FLOORS[n]
    for k, make in enumerate(rooms):
        make(f, y, np.random.default_rng(900 + 10 * n + k))
    return f
