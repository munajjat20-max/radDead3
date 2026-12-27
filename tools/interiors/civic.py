"""More for the insides of the public buildings, the resorts and the airport terminal, round what stands there.

Pieces are drawn with their front toward +v and turned by `yaw`: E looks toward +u, S toward -v, W toward -u.

    python tools/interiors/civic.py      lays every building's walk anew, as `furnish.py` will
"""
from functools import lru_cache
from pathlib import Path
import sys

import numpy as np

if __name__ == "__main__":
    sys.path[:0] = [str(Path(__file__).resolve().parents[1])]
from add_blocks import WOOD, block as frame
from add_civic import BOARD as SLATE, CIVIC
from add_services import KINDS
from interiors.common import Area, Space
from interiors.prison_support import (BLACK, BLUE, BOARD, CREAM, E, GREEN, KHAKI, LIT, OCHRE, P, PALE, PAPER, PLY, RED, S,
                                      SHADE, STEEL, TILE, W, Work)
from world_kit import DARK, GROUND as G, tint
from world_landmarks import terminal as terminal_block

UP, UP2 = G + 3.0, G + 6.0
TEAL, NAVY, WINE, SAGE = tint(82, 124, 124), tint(66, 82, 116), tint(128, 62, 66), tint(128, 146, 118)
OAK, SANDY, LINEN, SKY = tint(140, 104, 70), tint(184, 160, 118), tint(196, 192, 178), tint(120, 146, 164)
ORANGE, BAG = tint(182, 116, 56), tint(58, 66, 58)
PLASTER = (0.6, 0.58, 0.52)
CASES = [WINE, NAVY, SAGE, OCHRE, SHADE, TEAL]


def shade(c, k):
    return tuple(v * k for v in c)


class Civic(Work):
    """`Work` with plainer pieces, 10 to 80 triangles each, for buildings with many rooms."""

    # --- the room itself

    def leaf(self, u, v, y, facing, name="door_wood"):
        """A door standing open, flat against the wall beside its doorway."""
        self.m.picture(name, u, y + 1.04, v, 1.0, 2.04, facing, (1.4, 1.4, 1.4))

    def paint(self, u0, u1, v0, v1, y, colour, h=1.1, sides="nsew"):
        """The lower part of a room's walls; leave out the `sides` with doorways."""
        for k, args in {"n": (u0, u1, ("x", v0), 1), "s": (u0, u1, ("x", v1), -1), "w": (v0, v1, ("z", u0), 1), "e": (v0, v1, ("z", u1), -1)}.items():
            if k in sides:
                self.dado(args[0], args[1], y, args[2], args[3], colour, h)

    def carpet(self, u, v, y, w, d, colour, yaw=0.0):
        self.flat(u, v, y + 0.008, w, d, shade(colour, 0.6), yaw)
        self.flat(u, v, y + 0.013, w - 0.24, d - 0.24, colour, yaw)

    def stain(self, u, v, y, w=1.0, d=1.0):
        self.m.picture("blood", u, y + 0.02, v, w, d, "+y")

    def words(self, name, u, v, y, facing, w=1.8, h=None):
        self.m.picture(name, u, y, v, w, h or w / (4 if name.startswith("tag") else 8), facing)

    def curtains(self, u, v, y, yaw, w=2.2, colour=OCHRE):
        """Two curtains, one half off its rail."""
        with self.m.at(u, y, v, yaw):
            for s, low in ((-1, 0.12), (1, 0.45)):
                a, b = sorted((s * w / 2, s * (w / 2 - 0.5)))
                mid = (a + b) / 2
                self.m.quad(P, [(a, low, 0.05), (mid, low, 0.14), (mid, 2.45, 0.12), (a, 2.45, 0.05)], colour)
                self.m.quad(P, [(mid, low, 0.14), (b, low + 0.1, 0.05), (b, 2.45, 0.05), (mid, 2.45, 0.12)], shade(colour, 0.75))

    # --- sleeping and washing

    def divan(self, u, v, y, yaw, w=1.4, colour=WINE, bare=False, stop=True):
        """A bed 2 m long, its headboard at the wall (-z), the cover thrown back; `bare`: robbed of its bedding."""
        p = w / 2
        with self.put(u, v, y, w, 2.05, 0.55, yaw, stop):
            self.lean(w, 1.0, 0.05, 0.05, OAK, None, 0, 0, -0.98)
            self.block(0, 0.12, 0.03, w - 0.06, 0.22, 1.94, shade(OAK, 0.7), "-y +y -z")
            self.taper(0, 0.34, 0.03, w, 0.2, 1.96, w - 0.1, 1.88, LINEN if not bare else SANDY)
            if bare:
                self.spill(0.1, 0.3, 0.546, 0.7, 0.8, shade(OAK, 0.7))
                return
            for x in ((-p / 2, p / 2) if w > 1.2 else (0.0,)):
                self.taper(x, 0.54, -0.7, 0.58, 0.12, 0.36, 0.44, 0.24, PAPER)
            self.m.quad(P, [(-p, 0.56, 1.02), (p, 0.56, 1.02), (p, 0.57, 0.2), (-p, 0.57, -0.3)], colour)
            self.m.quad(P, [(-p, 0.16, 1.03), (p, 0.28, 1.03), (p, 0.56, 1.02), (-p, 0.56, 1.02)], shade(colour, 0.8))
            for s in (-1, 1):
                q = [(s * (p + 0.02), 0.2, 1.0), (s * (p + 0.02), 0.26, -0.05), (s * p, 0.57, -0.05), (s * p, 0.56, 1.02)]
                self.m.quad(P, q if s > 0 else q[::-1], shade(colour, 0.8))

    def pallet_bed(self, u, v, y, yaw=0.0, colour=KHAKI):
        """A mattress on the floor with a blanket, thin enough to step on."""
        with self.put(u, v, y, 0.8, 1.9, 0.05, yaw, False):
            self.block(0, 0, 0, 0.8, 0.045, 1.9, SANDY)
            self.spill(0.05, 0.25, 0.05, 0.95, 1.2, colour)
            self.flat(0, -0.7, 0.052, 0.5, 0.3, PAPER, 0.2)

    def bunks(self, u, v, y, yaw, colour=RED):
        """Two beds one over the other, a ladder at the side."""
        with self.put(u, v, y, 0.9, 2.05, 1.7, yaw):
            for z in (-1.0, 1.0):
                for x in (-0.42, 0.42):
                    self.m.post(P, x, z, 0, 1.7, 0.06, SHADE)
                self.block(0, 1.55, z, 0.8, 0.06, 0.04, SHADE, "")
            for k, h in enumerate((0.34, 1.24)):
                self.block(0, h, 0, 0.86, 0.06, 1.98, SHADE)
                self.taper(0, h + 0.06, 0, 0.84, 0.13, 1.94, 0.78, 1.86, LINEN)
                self.taper(0, h + 0.19, -0.72, 0.52, 0.09, 0.3, 0.4, 0.2, PAPER)
                self.m.quad(P, [(-0.43, h + 0.2, 0.97), (0.43, h + 0.2, 0.97), (0.43, h + 0.21, -0.1 + 0.5 * k), (-0.43, h + 0.21, 0.2)], colour)
                self.m.sheet(P, [(0.44, h - 0.2, 0.9), (0.44, h - 0.1, 0.1 + 0.5 * k), (0.43, h + 0.21, 0.5 * k), (0.43, h + 0.2, 0.95)], shade(colour, 0.8))

    def bodybag(self, u, v, y, yaw=0.0, stop=False):
        with self.put(u, v, y, 0.6, 1.9, 0.3, yaw, stop):
            self.taper(0, 0, 0.1, 0.56, 0.24, 1.5, 0.3, 1.2, BAG)
            self.taper(0, 0, -0.78, 0.4, 0.2, 0.34, 0.2, 0.16, BAG)
            self.flat(0, 0.1, 0.243, 0.03, 1.15, STEEL)

    def gurney(self, u, v, y, yaw, sheet=PALE, load=False):
        """A stretcher on wheels."""
        with self.put(u, v, y, 0.7, 2.0, 0.85, yaw):
            for z in (-0.65, 0.65):
                self.m.beam(P, (-0.28, 0.08, z), (0.28, 0.72, -z * 0.6), 0.04, SHADE)
                self.block(0, 0, z, 0.6, 0.08, 0.1, DARK, "-y")
            self.block(0, 0.7, 0, 0.7, 0.05, 1.98, STEEL)
            self.taper(0, 0.75, 0, 0.64, 0.09, 1.9, 0.58, 1.84, sheet)
            self.m.sheet(P, [(0.36, 0.25, 0.7), (0.36, 0.35, -0.2), (0.33, 0.84, -0.3), (0.33, 0.84, 0.8)], sheet)
        if load:
            self.bodybag(u, v, y + 0.83, yaw)
            self.marks.pop()

    def wc(self, u, v, y, yaw):
        with self.put(u, v, y, 0.42, 0.66, 0.8, yaw):
            self.block(0, 0.4, -0.24, 0.42, 0.4, 0.18, PALE, "-y -z")
            self.m.drum(P, 0, 0.08, 0, 0.4, 0.13, PALE, 6, False, 0.2)
            self.m.drum(P, 0, 0.08, 0.4, 0.41, 0.2, SHADE, 6)

    def sink(self, u, v, y, yaw, mirror=True):
        """A wash basin on its foot, 0.45 deep, a cracked mirror over it."""
        with self.put(u, v, y, 0.52, 0.45, 0.84, yaw):
            self.block(0, 0, -0.1, 0.14, 0.66, 0.14, PALE, "-y +y -z")
            self.taper(0, 0.64, 0, 0.34, 0.18, 0.36, 0.52, 0.45, PALE, False)
            self.flat(0, 0.0, 0.8, 0.5, 0.43, PALE)
            self.flat(0, 0.03, 0.805, 0.36, 0.26, SHADE)
            self.m.beam(P, (0, 0.8, -0.18), (0, 0.98, -0.04), 0.03, STEEL, 3)
            if mirror:
                self.block(0, 1.2, -0.215, 0.46, 0.6, 0.02, tint(138, 156, 158), "-y -z")
                self.m.beam(P, (-0.2, 1.3, -0.2), (0.15, 1.75, -0.2), 0.012, DARK, 3)

    def tub(self, u, v, y, yaw, w=1.5):
        """A bath along its wall, its inside dark with what dried there."""
        with self.put(u, v, y, w, 0.72, 0.55, yaw):
            self.taper(0, 0, 0, w - 0.08, 0.55, 0.66, w, 0.72, PALE)
            self.flat(0, 0, 0.553, w - 0.16, 0.54, shade(PALE, 0.55))
            self.flat(0.05, 0, 0.556, w - 0.4, 0.36, shade(OAK, 0.5))
            self.m.beam(P, (w / 2 - 0.1, 0.55, -0.3), (w / 2 - 0.1, 0.8, -0.12), 0.04, STEEL, 3)

    def wardrobe(self, u, v, y, yaw, w=1.1, colour=OAK, ajar=True, h=2.0):
        with self.put(u, v, y, w, 0.58, h, yaw):
            self.block(0, 0, -0.02, w, h, 0.54, colour, "-y -z")
            self.block(0, h, 0, w + 0.06, 0.05, 0.6, shade(colour, 1.3), "-z -y")
            self.block(w / 4, 0.08, 0.265, w / 2 - 0.05, h - 0.14, 0.03, shade(colour, 1.2), "-z -y")
            if ajar:
                a, b = -w / 2 + 0.04, -0.02
                self.m.quad(P, [(a, 0.08, 0.255), (b, 0.08, 0.255), (b, h - 0.08, 0.255), (a, h - 0.08, 0.255)], BLACK)
                self.m.quad(P, [(a + 0.08, 0.7, 0.262), (b - 0.1, 0.62, 0.262), (b - 0.14, 1.7, 0.262), (a + 0.1, 1.7, 0.262)], SKY)
                self.m.sheet(P, [(a - 0.04, 0.08, 0.26), (a - 0.1, 0.08, 0.26 + w * 0.45), (a - 0.1, h - 0.06, 0.26 + w * 0.45), (a - 0.04, h - 0.06, 0.26)][::-1], shade(colour, 1.2))
            else:
                self.block(-w / 4, 0.08, 0.265, w / 2 - 0.05, h - 0.14, 0.03, shade(colour, 1.2), "-z -y")

    def nightstand(self, u, v, y, yaw=0.0, colour=OAK, lamp=True):
        with self.put(u, v, y, 0.45, 0.42, 0.55, yaw):
            self.block(0, 0, 0, 0.45, 0.55, 0.4, colour)
            self.block(0, 0.3, 0.205, 0.38, 0.18, 0.02, shade(colour, 1.3), "-z -y")
            if lamp:
                self.m.drum(P, 0, -0.03, 0.55, 0.75, 0.05, SHADE, 4, False)
                self.m.drum(P, 0, -0.03, 0.73, 0.95, 0.15, CREAM, 6, False, 0.09)

    # --- sitting, waiting, paying

    def seats(self, u, v, y, yaw, n=4, colour=TEAL, gone=()):
        """A row of moulded seats on a beam; `gone`: the ones torn off."""
        w = 0.56
        with self.put(u, v, y, n * w, 0.6, 0.86, yaw):
            self.m.beam(P, (-n * w / 2, 0.34, 0), (n * w / 2, 0.34, 0), 0.07, SHADE)
            for x in (-n * w / 2 + 0.3, n * w / 2 - 0.3):
                self.block(x, 0, 0, 0.06, 0.32, 0.5, DARK, "-y +y")
            for k in range(n):
                if k in gone:
                    continue
                x = (k - (n - 1) / 2) * w
                a, b = x - w * 0.44, x + w * 0.44
                self.m.sheet(P, [(a, 0.43, 0.3), (b, 0.43, 0.3), (b, 0.39, -0.16), (a, 0.39, -0.16)], colour)
                self.m.sheet(P, [(a, 0.39, -0.14), (b, 0.39, -0.14), (b - 0.04, 0.86, -0.28), (a + 0.04, 0.86, -0.28)], shade(colour, 1.15))

    def sofa(self, u, v, y, yaw, w=1.9, colour=TEAL):
        """A sofa (or an armchair under 1.2 m wide), a cushion pulled out."""
        p = w / 2
        with self.put(u, v, y, w, 0.85, 0.8, yaw):
            self.block(0, 0.08, 0.04, w - 0.1, 0.32, 0.74, colour, "-y -z")
            self.taper(0, 0.4, 0.1, w - 0.34, 0.1, 0.62, w - 0.42, 0.54, shade(colour, 1.2))
            self.taper(0, 0.36, -0.3, w - 0.1, 0.46, 0.24, w - 0.16, 0.14, colour, True, 0, -0.04)
            for x in (-p + 0.09, p - 0.09):
                self.taper(x, 0.08, 0.02, 0.18, 0.52, 0.78, 0.16, 0.72, shade(colour, 0.9))

    def till(self, u, v, y, yaw, w, d=0.7, h=1.05, colour=TEAL, top=PLY):
        """A reception desk or bar: a panelled front, a kick board, an overhanging top."""
        with self.put(u, v, y, w, d, h, yaw):
            self.block(0, 0.1, 0, w - 0.06, h - 0.16, d - 0.1, colour, "-y +y")
            self.block(0, 0, 0, w - 0.16, 0.1, d - 0.2, DARK, "-y +y")
            self.block(0, h - 0.06, 0, w + 0.04, 0.06, d + 0.02, top, "")
            n = max(1, int(round(w / 0.9)))
            for k in range(n):
                x = (k - (n - 1) / 2) * w / n
                self.block(x, 0.2, d / 2 - 0.045, w / n - 0.14, h - 0.38, 0.015, shade(colour, 1.3), "-z -y -x +x")

    def keyboard(self, u, v, y, yaw=0.0, lit=False):
        """A tube monitor with its keyboard on a desk."""
        self.crt(u, v, y, yaw, lit, 0.4)
        c, s = np.cos(yaw), np.sin(yaw)
        with self.m.at(u + 0.34 * s, y, v + 0.34 * c, yaw + 0.1):
            self.block(0, 0, 0, 0.42, 0.03, 0.16, KHAKI)

    def dining(self, u, v, y, r=0.45, colour=PLY, laid=True):
        """A small round table on one foot."""
        self.stop(u - r * 0.85, u + r * 0.85, v - r * 0.85, v + r * 0.85, y, y + 0.75)
        self.m.drum(P, u, v, y, y + 0.05, r * 0.6, SHADE, 6)
        self.m.post(P, u, v, y, y + 0.7, 0.08, SHADE)
        self.m.drum(P, u, v, y + 0.7, y + 0.75, r, colour, 8)
        if laid:
            self.m.drum(P, u - 0.12, v + 0.1, y + 0.75, y + 0.77, 0.09, PALE, 6, True, 0.13)
            self.mug(u + 0.18, v - 0.08, y + 0.75, RED)

    def tipped(self, u, v, y, yaw, w=1.4, d=0.8, colour=PLY):
        """A table on its side, its top to +z: a barricade."""
        with self.put(u, v, y, w, 0.7, d, yaw):
            self.block(0, 0, 0.3, w, d, 0.05, colour)
            for x in (-w / 2 + 0.08, w / 2 - 0.08):
                for h in (0.1, d - 0.1):
                    self.m.beam(P, (x, h, 0.28), (x, h, -0.33), 0.05, SHADE)

    def rope(self, points, y, colour=WINE):
        """Queue posts with a belt between them; no colliders."""
        for u, v in points:
            self.m.drum(P, u, v, y, y + 0.04, 0.16, DARK, 6)
            self.m.post(P, u, v, y + 0.04, y + 0.95, 0.05, STEEL, True)
            self.mark(u, v, y, 0.12)
        for (a, b), (c, d) in zip(points, points[1:]):
            self.m.sheet(P, [(a, y + 0.82, b), (c, y + 0.82, d), (c, y + 0.89, d), (a, y + 0.89, b)], colour)

    # --- what is carried and stored

    def case(self, u, v, y, yaw=0.0, colour=NAVY, flat=False, stop=False, s=1.0):
        """A suitcase, upright or lying."""
        w, h, d = (0.62 * s, 0.2, 0.44 * s) if flat else (0.44 * s, 0.64 * s, 0.22)
        with self.put(u, v, y, w, d, h, yaw, stop):
            self.taper(0, 0.02, 0, w, h - 0.02, d, w * 0.94, d * 0.86, colour)
            if not flat:
                self.block(0, h, 0, 0.2, 0.05, 0.04, DARK)

    def spilt_case(self, u, v, y, yaw=0.0, colour=WINE):
        """A suitcase open on the floor, clothes pulled out of it."""
        with self.put(u, v, y, 0.8, 1.0, 0.1, yaw, False):
            self.block(0, 0, 0, 0.66, 0.14, 0.44, colour, "-y +y")
            self.flat(0, 0, 0.1, 0.64, 0.42, SKY)
            self.m.sheet(P, [(-0.33, 0.14, -0.22), (0.33, 0.14, -0.22), (0.33, 0.52, -0.42), (-0.33, 0.52, -0.42)], colour)
            self.spill(0.1, 0.5, 0.012, 0.7, 0.5, LINEN, 0.4)
            self.spill(-0.3, 0.55, 0.018, 0.4, 0.4, OCHRE, 1.0)

    def pile(self, u, v, y, w, d, n, rng, colours=CASES, stop=True, h=0.62):
        """Luggage heaped up; one collider."""
        for k in range(n):
            a, b = u + rng.uniform(-0.5, 0.5) * (w - 0.5), v + rng.uniform(-0.5, 0.5) * (d - 0.4)
            self.case(a, b, y, rng.uniform(-0.5, 0.5), colours[k % len(colours)], k % 3 == 2, False, rng.uniform(0.85, 1.1))
            self.marks.pop()
        if stop:
            self.stop(u - w / 2, u + w / 2, v - d / 2, v + d / 2, y, y + h)
        else:
            self.marks.append((u - w / 2, u + w / 2, v - d / 2, v + d / 2, y))

    def boxes(self, u, v, y, rng, w=1.2, d=0.7, n=4, tones=(PLY, BOARD, SANDY)):
        """A stack of cartons against a wall, two or three on the floor and the rest on them."""
        base = max(2, n - n // 3)
        for k in range(n):
            low = k < base
            a = u + ((k + 0.5) / base - 0.5) * w if low else u + rng.uniform(-0.25, 0.25) * w
            h = rng.uniform(0.38, 0.5) if low else 0.34
            with self.m.at(a, y if low else y + 0.44, v + rng.uniform(-0.04, 0.04), rng.uniform(-0.1, 0.1)):
                self.block(0, 0, 0, w / base - 0.05, h, d - 0.08, tones[k % len(tones)])
                self.flat(0, 0, h + 0.004, 0.07, d - 0.08, CREAM)
        self.stop(u - w / 2, u + w / 2, v - d / 2, v + d / 2, y, y + (0.8 if n > base else 0.46))

    def trolley2(self, u, v, y, yaw=0.0, w=0.8, d=0.48, h=0.86, colour=STEEL, kit=True):
        """A steel trolley with two trays: instruments, bottles, a bowl."""
        with self.put(u, v, y, w, d, h, yaw):
            for x in (-w / 2 + 0.03, w / 2 - 0.03):
                self.block(x, 0.06, 0, 0.03, h - 0.06, d - 0.06, colour, "-y +y -z +z")
            for t in (0.25, h - 0.04):
                self.block(0, t, 0, w, 0.04, d, colour, "")
            if kit:
                self.bottle(-0.25, -0.08, h, OCHRE, 0.2)
                self.m.drum(P, 0.02, 0.05, h, h + 0.07, 0.06, PALE, 6, True, 0.1)
                self.flat(0.26, 0.02, h + 0.004, 0.2, 0.3, TEAL)
                self.block(0, 0.29, 0, 0.5, 0.16, 0.3, PALE)

    def goods(self, u, v, y, yaw, w, name="goods", h=1.8, d=0.42, colour=SHADE):
        """Wall shelves: what is left on them is a picture behind real boards."""
        with self.put(u, v, y, w, d, h, yaw):
            self.block(0, 0, -d / 2 + 0.03, w, h, 0.06, colour, "-y -z")
            n = max(1, int(round(w / 1.7)))
            for k in range(n):
                self.m.picture(name, (k + 0.5) * w / n - w / 2, h / 2, -d / 2 + 0.07, w / n, h - 0.08)
            for x in (-w / 2 + 0.02, w / 2 - 0.02):
                self.block(x, 0, 0, 0.04, h, d, colour, "-y -z")
            for t in (0.1, h * 0.37, h * 0.68):
                self.block(0, t, 0, w - 0.06, 0.03, d - 0.02, shade(colour, 1.4), "-z -x +x")

    def machine2(self, u, v, y, yaw, colour=RED, name="goods"):
        """A vending machine, its glass broken in."""
        with self.put(u, v, y, 1.0, 0.75, 1.85, yaw):
            self.block(0, 0, 0, 1.0, 1.85, 0.75, colour)
            self.m.picture(name, -0.12, 1.12, 0.385, 0.68, 1.1)
            self.block(0.37, 0.9, 0.385, 0.16, 0.5, 0.02, SHADE, "-z -y")
            self.block(-0.1, 0.22, 0.385, 0.6, 0.2, 0.02, BLACK, "-z -y")

    def kitchen(self, u, v, y, yaw, w=2.4, colour=SAGE):
        """Base units with a hob and a sink, a shelf over them."""
        with self.put(u, v, y, w, 0.62, 0.92, yaw):
            self.block(0, 0.08, -0.02, w, 0.8, 0.56, colour, "-y -z +y")
            self.block(0, 0.88, 0, w, 0.04, 0.62, STEEL, "-z -y")
            n = int(round(w / 0.6))
            for k in range(n):
                x = (k - (n - 1) / 2) * w / n
                self.block(x, 0.14, 0.27, w / n - 0.06, 0.68, 0.02, BLACK if k == n - 2 else shade(colour, 1.3), "-z -y -x +x")
            self.block(-w / 2 + 0.35, 0.92, 0, 0.52, 0.02, 0.46, BLACK, "-y")
            self.pot(-w / 2 + 0.24, 0.05, 0.94, 0.12, 0.16)
            self.flat(w / 2 - 0.4, 0, 0.925, 0.46, 0.34, SHADE)
            self.m.beam(P, (w / 2 - 0.4, 0.92, -0.24), (w / 2 - 0.4, 1.16, -0.08), 0.03, SHADE, 3)
            self.block(0, 1.5, -0.2, w - 0.2, 0.03, 0.22, OAK, "-z")
            for k in range(3):
                self.mug(-w / 2 + 0.4 + 0.42 * k, -0.2, 1.53, CASES[k], 0.06, 0.14)

    def fridge(self, u, v, y, yaw, colour=PALE):
        with self.put(u, v, y, 0.65, 0.65, 1.75, yaw):
            self.block(0, 0, -0.03, 0.65, 1.75, 0.58, colour)
            self.block(0, 1.2, 0.27, 0.63, 0.53, 0.05, shade(colour, 1.1), "-z")
            self.m.quad(P, [(-0.29, 0.08, 0.265), (0.29, 0.08, 0.265), (0.29, 1.16, 0.265), (-0.29, 1.16, 0.265)], BLACK)
            self.m.sheet(P, [(-0.32, 0.06, 0.27), (-0.42, 0.06, 0.85), (-0.42, 1.18, 0.85), (-0.32, 1.18, 0.27)][::-1], colour)

    def wheelchair(self, u, v, y, yaw=0.0):
        with self.put(u, v, y, 0.6, 0.9, 0.9, yaw, False):
            for x in (-0.28, 0.28):
                ring = [(x, 0.3 + 0.3 * np.cos(t), -0.1 + 0.3 * np.sin(t)) for t in np.arange(8) * np.pi / 4]
                for a, b in zip(ring, ring[1:] + ring[:1]):
                    self.m.beam(P, a, b, 0.035, DARK, 3)
            self.block(0, 0.44, 0, 0.46, 0.05, 0.44, NAVY, "")
            self.m.sheet(P, [(-0.23, 0.46, -0.22), (0.23, 0.46, -0.22), (0.23, 0.92, -0.3), (-0.23, 0.92, -0.3)], NAVY)
            self.block(0, 0.1, 0.4, 0.4, 0.03, 0.16, SHADE, "-y")

    def easel(self, u, v, y, yaw, w=1.6, colour=CREAM, notes=5, seed=0):
        """An incident board on feet: a map, photographs, red string."""
        rng = np.random.default_rng(seed)
        with self.put(u, v, y, w, 0.3, 1.9, yaw):
            for x in (-w / 2 + 0.05, w / 2 - 0.05):
                self.block(x, 0, 0, 0.05, 0.75, 0.3, SHADE, "-y +y")
            self.block(0, 0.72, 0, w, 1.15, 0.05, colour, "")
            self.m.quad(P, [(-w * 0.42, 0.85, 0.03), (w * 0.1, 0.85, 0.03), (w * 0.14, 1.75, 0.03), (-w * 0.42, 1.75, 0.03)], SKY)
            self.m.quad(P, [(-w * 0.32, 1.0, 0.034), (0.0, 0.95, 0.034), (w * 0.04, 1.55, 0.034), (-w * 0.28, 1.65, 0.034)], SAGE)
            at = [(w * rng.uniform(-0.36, 0.42), rng.uniform(0.95, 1.7)) for _ in range(notes)]
            for a, b in at:
                self.m.quad(P, [(a - 0.07, b - 0.09, 0.04), (a + 0.07, b - 0.09, 0.04), (a + 0.07, b + 0.09, 0.04), (a - 0.07, b + 0.09, 0.04)], PAPER)
            for (a, b), (c, d) in zip(at, at[1:]):
                self.m.beam(P, (a, b, 0.05), (c, d, 0.05), 0.012, RED, 3)

    def coats(self, u, v, y, yaw, n=4, colour=OCHRE):
        """Turnout coats on their pegs, helmets over and boots under them."""
        w = 0.5 * n
        with self.put(u, v, y, w, 0.42, 1.95, yaw):
            self.block(0, 1.68, -0.18, w, 0.05, 0.06, OAK, "")
            self.block(0, 1.86, -0.05, w, 0.03, 0.3, OAK, "")
            for k in range(n):
                x = (k - (n - 1) / 2) * 0.5
                if k % 5 != 3:
                    self.taper(x, 0.62 + 0.06 * (k % 2), -0.06, 0.42, 1.02, 0.24, 0.24, 0.1, colour)
                    self.block(x, 0.86, 0.045, 0.4, 0.07, 0.02, LIT, "-z -y +y")
                if k % 4 != 1:
                    self.m.drum(P, x, -0.04, 1.89, 2.05, 0.14, RED if k % 2 else SANDY, 6, True, 0.07)
                self.block(x, 0, -0.03, 0.26, 0.3, 0.24, BLACK)

    def hoses(self, u, v, y, n=3, stop=True):
        """Rolled hoses, one on the other."""
        for k in range(n):
            with self.m.at(u + 0.03 * (k % 2), 0, v):
                self.m.drum(P, 0, 0, y + k * 0.14, y + k * 0.14 + 0.12, 0.36 - 0.02 * k, SANDY if k % 2 else OCHRE, 8)
        if stop:
            self.stop(u - 0.36, u + 0.36, v - 0.36, v + 0.36, y, y + 0.14 * n)

    def fall(self, u, v, y, w, yaw=0.0, colour=SHADE):
        """A ceiling panel come down, its edge still up: no collider."""
        with self.put(u, v, y, w, 0.9, 0.3, yaw, False):
            self.m.sheet(P, [(-w / 2, 0.02, 0.45), (w / 2, 0.03, 0.4), (w / 2 - 0.1, 0.22, -0.45), (-w / 2, 0.05, -0.4)], colour)


# --- the buildings as they stand ------------------------------------------------------------------

RESORTS = {"Rs_palm_lodge": (1, 9.0, 6.0), "Rs_villa": (2, 7.0, 5.0), "Rs_seaview_tower": (8, 11.0, 7.0)}    # as in resorts.py


@lru_cache
def standing(kind):
    """(colliders with today's furniture, walk) of a building."""
    if kind in KINDS:
        _, solid, walk, _, r = KINDS[kind][0]()
        return solid + r.solid, walk
    if kind in CIVIC:
        s, r, walk, *_ = CIVIC[kind]()
        return s.solid + r.solid, walk
    if kind in RESORTS:
        return frame(*RESORTS[kind], (-1.3, 1.3), 2.6)[1:]
    return terminal_block()[1:]


def area(kind, f, spaces, node="more", starts=None):
    solid, walk = standing(kind)
    if starts is None:
        levels = {round(s.y, 2) for s in spaces}
        starts = [next(p for p in walk[1:] if abs(p[2] - y) < 0.015) for y in sorted(levels)]
    return Area(f"Int_{kind}_{node}", f.m, f.solid, host=kind, spaces=spaces, shell=solid, starts=starts, marks=f.marks, built=f.built)


# --- hospital, clinic -----------------------------------------------------------------------------

def hospital():
    f, rng = Civic(), np.random.default_rng(501)
    # ground floor: waiting hall, emergency room, toilets
    f.wall((1.6, -4.75), (1.6, -0.7), G, [(-2.5, -1.2)], PALE)
    f.wall((1.6, -0.7), (7.75, -0.7), G, (), PALE)
    f.wall((-7.75, -1.9), (-5.2, -1.9), G, (), PALE)
    f.wall((-5.2, -1.9), (-5.2, 0.7), G, [(-1.4, -0.2)], PALE)
    f.wall((-7.75, 0.7), (-5.2, 0.7), G, (), PALE)
    f.paint(1.66, 7.75, -4.75, -0.76, G, TEAL, sides="ns")
    f.paint(1.54, 7.75, -0.64, 4.75, G, TEAL, sides="n")
    f.dado(-7.75, -5.2, G, ("x", 0.76), 1, TEAL)
    f.wc(-7.41, -1.4, G, E)
    f.block(-7.25, G + 0.2, -0.7, 0.95, 1.7, 0.05, TEAL, "")
    f.wc(-7.41, -0.1, G, E)
    f.sink(-6.2, 0.41, G, S)
    f.carpet(-6.45, -0.6, G, 2.4, 2.4, TILE)
    f.seats(-4.3, 2.78, G, 0.0, 4)
    f.seats(-4.3, 2.12, G, S, 4, gone=(2,))
    f.gurney(-1.9, -1.5, G, E + 0.2, load=True)
    f.wheelchair(0.4, 0.9, G, 2.4)
    f.easel(-1.9, 1.0, G, 0.25, 1.3, notes=4, seed=1)
    f.words("triage", -1.88, 1.07, G + 1.95, "+z", 1.3)
    f.machine2(-7.36, 2.3, G, E)
    f.keyboard(3.2, 0.75, G + 1.1, S, True)
    f.sheets(4.3, 0.75, G + 1.1, 5, rng)
    f.mug(4.9, 0.6, G + 1.1)
    f.swivel(3.6, -0.15, G, 0.5)
    f.notices(3.3, -0.64, G, 0.0)
    f.words("infirmary", 5.6, -0.63, G + 2.3, "+z", 2.4)
    f.tipped(5.2, 2.5, G, 0.3)
    f.pile(3.4, 3.9, G, 1.4, 0.7, 4, rng)
    f.bodybag(-3.7, -2.3, G, E + 0.1)
    f.screen(5.05, -4.4, -2.0, G, SKY)
    f.trolley2(3.0, -4.3, G)
    f.sink(2.1, -0.99, G, S, False)
    f.bodybag(2.3, -3.4, G, 0.15)
    f.goods(7.35, -4.52, G, 0.0, 0.7)
    f.stain(3.2, -1.3, G, 0.9, 0.8)
    for u, v in ((-2.0, 3.4), (4.4, 2.6), (4.7, -2.6)):
        f.lamp(u, v, G, on=v < 0, loose=u == 4.4)
    # the wards: a corridor along the back, a wide ward, and a closed room on the left
    for k, y in enumerate((UP, UP2)):
        f.wall((-7.75, -1.94), (7.75, -1.94), y, [(-4.9, -3.6), (0.5, 1.8)], PALE)
        f.wall((-0.9, -1.94), (-0.9, 4.75), y, (), PALE)
        for a, b in ((-7.75, -4.95), (-3.55, 0.45), (1.85, 7.2)):
            f.dado(a, b, y, ("x", -2.0), -1, SAGE)
        f.dado(-1.94, 4.75, y, ("z", -0.84), 1, SAGE)
        f.leaf(2.36, -1.86, y, "+z")
        f.seats(3.2, -4.4, y, 0.0, 4, gone=(1,) if k else ())
        f.trolley(5.6, -4.38, y, 0.05, rng)
        if k:
            f.gurney(0.3, -4.36, y, E)
        else:
            f.wheelchair(0.3, -4.1, y, 0.7)
        f.words("arrow", -0.4, -3.0, y + 0.02, "+y", 0.4, 0.9)
        f.stain(5.3, -3.0, y, 1.0, 0.8)
        f.lamp(-3.0, -2.8, y, on=not k)
        f.lamp(4.0, -2.8, y, loose=bool(k))
        f.ward_bed(0.24, 0.55, y, E, straps=bool(k))    # the ward: one more bed, the nurses' desk, a trolley
        f.drip(-0.6, 1.25, y)
        f.desk(4.3, -0.45, y, 0.0, 1.6, 0.7, PALE)
        f.swivel(4.2, -1.15, y, 0.4)
        f.keyboard(4.7, -0.45, y + 0.75, S)
        f.sheets(4.0, -0.4, y + 0.75, 4, rng)
        f.trolley2(3.2 if k else 5.9, 1.35, y, 0.2)
        f.notices(4.3, -1.88, y, 0.0, ("timetable", "poster_strain"), 1.0)
        f.lamp(2.6, 1.4, y, on=bool(k))
        f.lamp(5.6, 1.4, y)
    # first floor left: the isolation room, behind sheeting
    y = UP
    f.words("quarantine", -4.25, -1.99, y + 2.35, "-z", 1.9)
    f.leaf(-3.0, -1.99, y, "-z", "door_steel")
    for u, v, yaw, c in ((-6.68, 0.2, E, PALE), (-6.68, 3.6, E, CREAM), (-2.03, 3.6, W, PALE)):
        f.ward_bed(u, v, y, yaw, c, straps=c is CREAM, messy=c is PALE)
    f.drip(-7.4, 1.0, y)
    for u in (-5.4, -4.2):    # plastic sheets hung from the ceiling, one torn
        f.m.sheet(P, [(u, y + 0.1, 1.3), (u + 1.1, y + 0.3 + 0.9 * (u > -5), 1.35), (u + 1.1, y + 2.7, 1.3), (u, y + 2.7, 1.3)], shade(SKY, 1.3))
    f.mark(-4.2, 1.3, y, 0.3)
    f.bodybag(-2.0, 1.2, y, E)
    f.sink(-1.2, -0.6, y, W)
    f.goods(-6.9, -1.67, y, 0.0, 1.6)
    f.lamp(-4.4, 2.6, y, loose=True)
    f.stain(-4.0, 0.2, y, 1.2, 1.2)
    # second floor left: the operating theatre
    y = UP2
    f.words("tag_dead", -6.2, -2.01, y + 1.5, "-z", 2.2)
    f.leaf(-3.0, -1.99, y, "-z", "door_steel")
    f.carpet(-4.3, 1.5, y, 5.8, 5.4, TILE)
    with f.put(-4.3, 1.7, y, 0.75, 2.0, 0.95, 0.12):
        f.taper(0, 0, 0, 0.5, 0.7, 0.8, 0.26, 0.4, SHADE)
        f.block(0, 0.7, 0, 0.6, 0.1, 1.95, STEEL)
        f.taper(0, 0.8, 0, 0.62, 0.12, 1.9, 0.54, 1.84, TEAL)
        f.m.sheet(P, [(0.33, 0.2, 0.5), (0.33, 0.35, -0.5), (0.31, 0.9, -0.6), (0.31, 0.9, 0.7)], TEAL)
    f.m.beam(P, (-4.0, y + 2.8, 1.9), (-4.4, y + 2.25, 1.6), 0.06, STEEL)    # the lamp on its arm
    f.m.drum(P, -4.4, 1.6, y + 2.05, y + 2.25, 0.42, PALE, 8, True, 0.2)
    f.m.quad(P, [(-4.7, y + 2.045, 1.3), (-4.1, y + 2.045, 1.3), (-4.1, y + 2.045, 1.9), (-4.7, y + 2.045, 1.9)], LIT)
    with f.put(-5.6, 2.9, y, 0.6, 0.6, 1.35, 0.5):    # the anaesthetist's machine
        f.block(0, 0.1, 0, 0.56, 0.8, 0.5, PALE)
        f.block(0, 0.9, -0.1, 0.5, 0.4, 0.3, SHADE)
        f.block(0, 1.0, 0.055, 0.36, 0.22, 0.01, BLACK, "-z")
        f.m.drum(P, 0.4, 0, 0, 0.95, 0.1, GREEN, 6)
        f.m.beam(P, (0.2, 0.9, 0.2), (0.7, 1.0, -0.4), 0.04, BLACK)
    f.trolley2(-3.1, 2.6, y, 1.2)
    f.goods(-7.5, 1.0, y, E, 2.2, colour=STEEL)
    f.sink(-6.9, -1.65, y, 0.0)
    f.sink(-6.2, -1.65, y, 0.0)
    f.goods(-1.2, 3.4, y, W, 1.6, colour=STEEL)
    f.bodybag(-6.6, 4.1, y, E, True)
    f.bodybag(-2.1, -0.9, y, 0.2)
    f.stain(-4.2, 0.2, y, 1.4, 1.2)
    return [area("Svc_hospital", f, [
        Space("waiting_hall", -7.75, 7.75, 0.76, 4.75, G, True), Space("stair_hall", -5.14, 1.54, -3.7, 0.76, G),
        Space("emergency", 1.66, 7.75, -4.75, -0.76, G), Space("toilets", -7.75, -5.26, -1.84, 0.64, G)]
        + [Space(f"{n}_{k}", a, b, c, d, y) for k, y in ((1, UP), (2, UP2)) for n, a, b, c, d in
           (("corridor", -7.75, 7.75, -3.6, -2.0), ("ward", -0.84, 7.75, -1.88, 4.75), (("isolation", "theatre")[k - 1], -7.75, -0.96, -1.88, 4.75))])]


def clinic():
    f, rng = Civic(), np.random.default_rng(502)
    f.wall((-4.75, -0.7), (4.75, -0.7), G, [(-3.5, -2.2), (-0.7, 0.6)], PALE)
    f.wall((-1.3, -3.75), (-1.3, -0.7), G, (), PALE)
    f.paint(-1.24, 4.75, -3.75, -0.76, G, SAGE, sides="nwe")
    f.dado(0.65, 4.75, G, ("x", -0.64), 1, SAGE)
    f.dado(-2.15, -0.75, G, ("x", -0.64), 1, SAGE)
    # the waiting room
    f.seats(-4.42, 1.0, G, E, 4, SAGE)
    f.seats(-3.2, 3.42, G, S, 3, SAGE, (0,))
    f.dining(-2.7, 1.5, G, 0.4)
    f.sheets(-2.7, 1.5, G + 0.75, 3, rng, 0.2)
    f.mesh("plant", 4.3, G, 3.3, 0.3)
    f.seats(4.42, 2.0, G, W, 2, SAGE)
    f.keyboard(2.2, 0.5, G + 1.1, S)
    f.sheets(3.2, 0.5, G + 1.1, 4, rng)
    f.swivel(2.6, -0.2, G, 0.4, SAGE)
    f.words("pharmacy", -2.85, -0.63, G + 2.38, "+z", 2.0)
    f.notices(-1.45, -0.64, G, 0.0, ("poster_strain",), 0.5)
    f.notices(3.0, -0.64, G, 0.0, ("poster_strain", "timetable", "poster_missing"))
    f.tipped(1.6, 2.6, G, 2.9, 1.3)
    f.fallen_chair(0.2, 1.8, G, 1.0)
    f.stain(-0.9, 1.0, G, 1.0, 1.1)
    f.lamp(-2.0, 1.8, G, loose=True)
    f.lamp(2.4, 1.8, G)
    # the dispensary: shelves emptied over a counter
    f.goods(-1.57, -2.4, G, W, 1.5)
    f.boxes(-4.4, -1.35, G, rng, 0.6, 0.6, 3)
    f.pallet_bed(-3.0, -2.45, G, E, SAGE)
    f.litter(-2.6, -1.5, G, "papers", 1.2, 1.0)
    f.lamp(-3.0, -2.2, G)
    # the treatment room
    f.desk(1.6, -2.0, G, S, 1.3, 0.65, PALE)
    f.sheets(1.5, -2.0, G + 0.75, 4, rng, 0.3)
    f.keyboard(1.95, -2.0, G + 0.75, 0.2)
    f.fallen_chair(0.5, -2.2, G, 2.5)
    f.sink(-1.01, -2.2, G, E)
    f.trolley2(4.4, -1.0, G)
    f.lamp(2.0, -2.2, G, on=True)
    return [area("Svc_clinic", f, [Space("waiting_room", -4.75, 4.75, -0.64, 3.75, G), Space("dispensary", -4.75, -1.36, -3.75, -0.76, G),
                                   Space("treatment", -1.24, 4.75, -3.75, -0.76, G)])]


# --- police -----------------------------------------------------------------------------------------

def police():
    f, rng = Civic(), np.random.default_rng(503)
    f.wall((-4.75, 0.5), (-1.5, 0.5), G)
    f.wall((-1.5, 0.5), (-1.5, 3.75), G, [(1.2, 2.4)])
    f.paint(-4.75, -1.56, 0.56, 3.75, G, NAVY, sides="nw")
    f.dado(-4.75, -1.5, G, ("x", 0.44), -1, NAVY)
    # the interview room
    f.table(-3.4, 1.95, G, 0.75, 1.3, 0.74, STEEL)
    f.chair(-4.1, 1.95, G, E, colour=NAVY)
    f.chair(-2.7, 2.1, G, W + 0.3, colour=NAVY)
    f.mug(-3.3, 1.6, G + 0.74)
    f.sheets(-3.4, 2.2, G + 0.74, 3, rng, 0.2)
    f.m.beam(P, (-3.4, G + 2.8, 1.95), (-3.4, G + 2.1, 1.95), 0.02, DARK, 3)
    f.m.drum(P, -3.4, 1.95, G + 1.9, G + 2.1, 0.24, GREEN, 6, False, 0.07)
    f.block(-3.2, G + 1.1, 0.565, 1.4, 0.85, 0.02, tint(96, 112, 118), "-z")    # the one-way mirror, a hole in it
    f.m.quad(P, [(-3.0, G + 1.35, 0.58), (-2.75, G + 1.4, 0.58), (-2.8, G + 1.7, 0.58), (-3.05, G + 1.62, 0.58)], BLACK)
    f.cabinet(-1.8, 3.42, G, S)
    f.stain(-4.1, 3.0, G, 0.8, 0.9)
    # the front office and the desks behind the counter
    f.bench(-3.2, 0.2, G, 2.2)
    f.notices(-3.2, 0.44, G, S, ("poster_missing", "poster_zone", "poster_missing", "poster_evac"), 1.7)
    f.seats(3.3, 3.4, G, S, 4, NAVY)
    f.words("enquiries", 2.8, 0.215, G + 0.62, "+z", 2.0)
    f.keyboard(2.1, -0.05, G + 1.1, S)
    f.sheets(3.2, -0.1, G + 1.1, 5, rng)
    f.tipped(0.75, 1.9, G, 1.2, 1.3)
    f.sheets(1.8, 1.4, G + 0.004, 5, rng, 0.6)
    f.mark(1.8, 1.5, G)
    f.desk(2.9, -1.85, G, 0.0)
    f.keyboard(3.3, -1.85, G + 0.75, S, True)
    f.sheets(2.6, -1.8, G + 0.75, 4, rng, 0.3)
    f.swivel(2.8, -2.6, G, 0.3, NAVY)
    f.cabinet(4.44, -2.35, G, W, 2)
    f.cabinet(4.44, -1.85, G, W)
    f.lamp(3.0, -1.6, G, on=True)
    f.lamp(1.0, 2.2, G, loose=True)
    f.stain(-1.5, -1.0, G, 1.2, 1.2)
    # upstairs: the detectives' room, the evidence store
    y = UP
    f.wall((2.0, -3.75), (2.0, 0.55), y, [(-1.9, -0.6)])
    f.easel(-1.2, -1.2, y, 0.0, 1.9, notes=7, seed=3)
    for u, v, yaw, c in ((-3.6, 2.7, 0.0, OAK), (-3.6, 0.4, S, OAK), (-0.6, 2.6, 0.1, OAK)):
        f.desk(u, v, y, yaw, 1.4, 0.7, c)
        f.keyboard(u + 0.35, v, y + 0.75, yaw + S, v < 1)
        f.sheets(u - 0.3, v, y + 0.75, 4, rng, 0.25)
        f.swivel(u, v - 0.75 * np.cos(yaw), y, yaw + rng.uniform(-0.6, 0.6), NAVY)
    f.mug(-3.2, 2.5, y + 0.75, RED)
    f.cabinet(-4.44, 1.4, y, E, 1)
    f.cabinet(-4.44, 1.9, y, E)
    f.pallet_bed(0.7, 0.4, y, 0.1, NAVY)
    f.words("tag_hear", -2.4, 3.74, y + 0.62, "-z", 1.9)
    f.lamp(-2.4, 1.4, y, on=True)
    f.words("control", 1.93, -1.25, y + 2.35, "-x", 1.6)
    f.closet(4.49, -1.3, y, W, 4, NAVY, (0, 2, 3))
    f.table(2.75, 0.0, y, 1.0, 0.7, 0.8, STEEL)
    f.boxes(2.4, -3.0, y, rng, 0.6, 0.6, 3)
    f.sheets(3.4, -0.9, y + 0.004, 5, rng, 0.5)
    for k in range(4):    # bags of evidence, cut open
        f.block(2.5 + 0.18 * k, y + 0.8, 0.0 + 0.1 * (k % 2), 0.14, 0.08 + 0.05 * (k % 3), 0.2, (PLY, CREAM, KHAKI, PLY)[k])
    f.words("tag_out", 2.07, -3.0, y + 1.6, "+x", 1.3)
    f.lamp(3.3, -1.4, y)
    return [area("Svc_police", f, [
        Space("front_office", -1.44, 4.75, 0.2, 3.75, G), Space("stair_foot", -4.75, 0.6, -2.7, 0.44, G), Space("desks", 0.6, 4.75, -3.25, -0.4, G),
        Space("interview", -4.75, -1.56, 0.56, 3.75, G), Space("detectives", -4.75, 1.55, -2.65, 3.75, UP), Space("evidence", 2.06, 4.75, -3.75, 0.55, UP)])]


def police_post():
    f, rng = Civic(), np.random.default_rng(504)
    f.desk(-1.5, -0.55, G, 0.0)
    f.keyboard(-1.1, -0.55, G + 0.75, S)
    f.sheets(-1.8, -0.5, G + 0.75, 4, rng, 0.3)
    f.mug(-1.4, -0.3, G + 0.75)
    f.swivel(-1.5, -1.4, G, 0.5, NAVY)
    with f.put(-1.3, -3.02, G, 1.1, 0.6, 0.9, 0.0):    # the radio on its bench
        f.block(0, 0.7, 0, 1.1, 0.05, 0.6, OAK, "")
        for x in (-0.48, 0.48):
            f.block(x, 0, 0, 0.06, 0.7, 0.5, OAK, "-y +y")
        f.block(-0.1, 0.75, -0.05, 0.6, 0.3, 0.34, KHAKI)
        f.m.picture("panel", -0.1, 0.9, 0.125, 0.54, 0.25)
        f.m.beam(P, (-0.35, 1.05, -0.1), (-0.35, 1.9, -0.15), 0.015, DARK, 3)
        f.block(0.36, 0.75, 0.1, 0.1, 0.16, 0.1, BLACK)
    f.cabinet(0.95, -3.0, G, 0.0, 1)
    f.seats(3.0, 3.0, G, S, 3, NAVY)
    f.keyboard(1.6, 0.95, G + 1.1, S)
    f.sheets(2.6, 0.95, G + 1.1, 4, rng)
    f.notices(-1.4, 3.35, G, S)
    f.mug(-2.3, 2.5, G + 0.74, RED)
    f.books(-2.95, 2.4, G + 0.74, 3, rng)
    f.pallet_bed(-3.3, 0.6, G, 0.1, NAVY)
    f.tipped(-0.9, 1.35, G, -0.5, 1.2)
    f.wc(1.9, -2.95, G, 0.0)
    f.lamp(-1.4, 0.4, G, on=True)
    f.sheets(-0.2, 0.3, G + 0.004, 4, rng, 0.4)
    return [area("Svc_police_post", f, [Space("office", -4.35, 1.44, -3.35, 3.35, G), Space("front_desk", 1.5, 4.35, -0.85, 3.35, G), Space("cell", 1.56, 4.35, -3.35, -0.95, G)])]


# --- fire -------------------------------------------------------------------------------------------

def pump(f, u, v, y, yaw):
    """A portable fire pump on two wheels, half taken apart."""
    with f.put(u, v, y, 0.9, 1.7, 1.0, yaw):
        for x in (-0.38, 0.38):
            f.m.beam(P, (x, 0.35, -0.7), (x, 0.35, 0.8), 0.06, RED)
            f.m.beam(P, (x - 0.05 * np.sign(x), 0.26, 0.0), (x + 0.08 * np.sign(x), 0.26, 0.0), 0.52, BLACK, 8, True)
        f.block(0, 0.38, -0.25, 0.6, 0.45, 0.7, RED)
        f.block(0, 0.83, -0.25, 0.36, 0.14, 0.4, SHADE)
        f.m.beam(P, (0, 0.62, 0.15), (0, 0.62, 0.55), 0.44, STEEL, 8, True)
        f.m.beam(P, (0.1, 0.62, 0.4), (0.5, 0.7, 0.55), 0.14, SHADE, 6, True)
        f.m.picture("panel", 0, 0.6, -0.61, 0.5, 0.3, "-z")
        f.m.beam(P, (0, 0.35, 0.8), (0, 0.04, 1.25), 0.05, SHADE)
    f.block(u - 0.7, y, v + 0.3, 0.3, 0.16, 0.2, STEEL)
    f.mark(u - 0.7, v + 0.3, y, 0.2)


def fire():
    f, rng = Civic(), np.random.default_rng(505)
    f.wall((-2.8, -4.75), (-2.8, 4.75), G, [(-2.4, -1.1), (0.7, 1.9)])
    f.wall((-6.75, -0.1), (-2.8, -0.1), G)
    # the bay: turnout coats, a pump in pieces, a ladder, cones
    f.coats(-2.5, 3.0, G, E, 4)
    f.coats(-2.5, -3.6, G, E, 3)
    pump(f, 1.4, 1.1, G, 0.25)
    for v in (-0.22, 0.22):    # a ladder on the floor
        f.m.beam(P, (-0.6, G + 0.05, -2.6 + v), (3.2, G + 0.05, -2.9 + v), 0.06, STEEL)
    for k in range(9):
        f.m.beam(P, (-0.4 + 0.42 * k, G + 0.05, -2.82 - 0.033 * k), (-0.4 + 0.42 * k, G + 0.05, -2.38 - 0.033 * k), 0.03, STEEL, 3)
    f.mark(0.4, -2.7, G)
    f.mark(2.4, -2.8, G)
    for u, v in ((3.7, 3.9), (3.95, 3.4), (0.4, 2.6)):
        f.m.drum(P, u, v, G, G + 0.5, 0.17, ORANGE, 6, False, 0.03)
        f.mark(u, v, G, 0.15)
    f.gurney(3.9, 1.2, G, 0.2, ORANGE)
    f.mesh("toolbox", 4.2, G + 0.85, -1.2, 0.3, stop=False)
    f.hoses(-0.5, -1.0, G, 3)
    f.hoses(0.4, -0.9, G, 2)
    f.extinguisher(-2.74, 0.1, G, E)
    f.words("tag_help", 6.74, 3.6, G + 1.6, "-x", 2.0)
    for v in (-2.4, 2.4):
        f.lamp(1.8, v, G, on=v > 0)
        f.lamp(4.8, v, G)
    f.stain(0.2, 3.4, G, 1.3, 1.2)
    # the bunk room
    f.bunks(-5.6, -0.63, G, E)
    f.bunks(-4.4, -4.28, G, E)
    f.closet(-3.12, -3.6, G, W, 3, RED, (1,))
    f.bench(-4.5, -2.2, G, 1.4)
    f.spilt_case(-5.4, -2.0, G, 0.6)
    f.notices(-3.6, -0.16, G, S, ("timetable", "poster_strain"), 0.9)
    f.lamp(-4.8, -2.4, G)
    # the watch room: kitchen, table, radio
    f.kitchen(-6.42, 2.0, G, E, 2.4, RED)
    f.fridge(-6.4, 3.7, G, E)
    f.table(-4.6, 2.3, G, 0.8, 1.5, 0.75)
    f.tray(-4.6, 1.9, G + 0.75, 1.5, rng)
    f.tray(-4.5, 2.7, G + 0.75, 1.7, rng, False)
    f.mug(-4.4, 2.3, G + 0.75, RED)
    f.chair(-5.2, 2.2, G, E + 0.2)
    f.chair(-3.95, 2.7, G, W)
    f.fallen_chair(-4.4, 3.9, G, 0.6)
    f.desk(-4.9, 0.36, G, 0.0, 1.3, 0.65)
    with f.m.at(-5.1, G + 0.75, 0.3):
        f.block(0, 0, 0, 0.6, 0.32, 0.3, KHAKI)
        f.m.picture("panel", 0, 0.16, 0.155, 0.54, 0.26)
    f.swivel(-4.8, 1.0, G, 2.8, RED)
    f.lamp(-4.6, 2.3, G, on=True)
    return [area("Svc_fire", f, [Space("engine_bay", -2.74, 6.75, -4.75, 4.75, G, True), Space("bunk_room", -6.75, -2.86, -4.75, -0.16, G), Space("watch_room", -6.75, -2.86, -0.04, 4.75, G)])]


def fire_post():
    f, rng = Civic(), np.random.default_rng(506)
    pump(f, -0.7, -1.9, G, 0.2)
    f.coats(3.34, 0.0, G, W, 3)
    for k in range(3):    # helmets over the coats that hang here
        f.block(-3.42, G + 1.86, 2.85 + 0.7 * k, 0.24, 0.03, 0.4, OAK, "")
        f.m.drum(P, -3.4, 2.85 + 0.7 * k, G + 1.89, G + 2.05, 0.14, RED if k % 2 else SANDY, 6, True, 0.07)
    f.mesh("radio", 2.6, G + 0.74, 1.9, W, 0.7, stop=False)
    f.sheets(2.7, 1.2, G + 0.74, 5, rng, 0.3)
    f.mug(2.5, 0.6, G + 0.74, RED)
    f.bottle(2.9, 0.5, G + 0.74)
    f.chair(2.0, 1.2, G, E + 0.3)
    f.spill(2.6, 3.6, G + 0.625, 0.9, 1.2, OCHRE)
    f.hoses(0.7, 1.6, G, 2)
    f.case(1.4, 3.7, G, 0.4, NAVY)
    f.case(1.1, 4.3, G, -0.2, WINE, True)
    for v in (-0.2, 0.2):    # a short ladder on the wall hooks
        f.m.beam(P, (3.5, G + 2.3 + v, -4.4), (3.5, G + 2.3 + v, -1.4), 0.06, STEEL)
    for k in range(8):
        f.m.beam(P, (3.5, G + 2.1, -4.2 + 0.38 * k), (3.5, G + 2.5, -4.2 + 0.38 * k), 0.03, STEEL, 3)
    for u, v in ((1.6, -4.6), (1.9, -4.2), (-1.7, 0.2)):
        f.m.drum(P, u, v, G, G + 0.5, 0.17, ORANGE, 6, False, 0.03)
        f.mark(u, v, G, 0.15)
    f.boxes(1.0, -4.85, G, rng, 1.1, 0.6, 4)
    f.words("tag_help", -3.54, -1.0, G + 1.5, "+x", 1.9)
    f.lamp(0.0, -2.0, G, "z", on=True)
    f.lamp(0.0, 2.2, G, "z", loose=True)
    f.stain(0.2, 3.2, G)
    return [area("Svc_fire_post", f, [Space("engine_bay", -3.55, 3.55, -5.25, 5.25, G, True)])]


# --- town hall, bus station, school, post office, library, supermarket, utilities ----------------

def town_hall():
    f, rng = Civic(), np.random.default_rng(507)
    # ground: lobby and front hall around existing counter (1.6..4.6, 0.2..0.9), wall (0.9..6.95,-1.3 gap 1.4..2.6),
    # benches (-6.62..-6.18, 1.1..4.1) and (-4.5..-1.9, 4.38..4.82), stair (-5.95..-1.75, -5.15..-4.15)
    f.paint(-6.95, 6.95, -5.15, 5.15, G, NAVY, h=1.05, sides="ew")
    f.dado(0.95, 6.95, G, ("x", -1.24), 1, NAVY)
    f.dado(2.65, 6.95, G, ("x", -1.36), -1, NAVY)
    f.keyboard(2.4, 0.55, G + 1.1, S, True)
    f.sheets(3.6, 0.55, G + 1.1, 5, rng, 0.35)
    f.mug(4.25, 0.45, G + 1.1, RED)
    f.swivel(3.1, -0.35, G, 0.3, NAVY)
    f.rope([(1.5, 2.0), (2.7, 2.0), (3.9, 2.0), (4.8, 2.0)], G, WINE)
    f.easel(-2.6, 0.3, G, 0.15, 1.7, notes=6, seed=11)
    f.words("enquiries", 4.6, -1.23, G + 2.2, "+z", 1.8)
    f.notices(-0.1, -5.1, G, 0.0, ("poster_evac", "poster_zone", "poster_missing", "timetable"), 1.6)
    f.seats(5.9, 3.6, G, W, 3, WINE)
    f.dining(4.8, 3.4, G, 0.4, OAK)
    f.pile(-4.4, 2.6, G, 1.4, 0.8, 5, rng)
    f.spilt_case(-3.0, 2.9, G, 0.6, NAVY)
    f.tipped(-1.2, 2.4, G, 0.35, 1.4)
    f.boxes(6.35, 0.9, G, rng, 0.9, 0.6, 4)
    f.mesh("plant", 6.3, G, 4.5, 0.2)
    f.words("shelter", -4.4, 5.08, G + 2.35, "-z", 2.6)
    f.stain(-0.8, 1.3, G, 1.0, 1.1)
    f.stain(2.1, -0.2, G, 0.9, 0.8)
    # stair_hall (-6.95..0.84, -4.05..-1.24): keep walk (0,-2.2)->(-3.0,-3.7)->(-6.45,-3.55)->(-6.45,-4.65) clear
    f.desk(-3.0, -1.6, G, 0.0, 1.4, 0.6, OAK)
    f.sheets(-3.0, -1.6, G + 0.75, 4, rng, 0.25)
    f.swivel(-3.0, -2.25, G, 0.3, NAVY)
    f.extinguisher(0.65, -2.6, G, W)
    f.boxes(-5.8, -1.75, G, rng, 0.9, 0.6, 4)
    f.mark(-1.4, -2.6, G, 0.35)
    for u, v in ((-3.4, -2.1), (0.0, -2.4), (3.2, 2.6), (-3.8, 1.4)):
        f.lamp(u, v, G, on=(u == 3.2), loose=(u == -3.8))
    # ground back-right: records office (existing rack 3.4..6.9,-5.1..-4.7; table 4.1..5.9,-3.2..-2.4)
    f.cabinet(1.4, -4.75, G, 0.0, 1, SHADE)
    f.cabinet(1.9, -4.75, G, 0.0, None, SHADE)
    f.cabinet(2.4, -4.75, G, 0.0, 2, SHADE)
    f.desk(2.8, -3.55, G, E, 1.3, 0.65, OAK)
    f.sheets(2.8, -3.5, G + 0.75, 4, rng, 0.3)
    f.swivel(1.95, -3.55, G, E + 0.4, WINE)
    f.sheets(4.9, -2.8, G + 0.75, 6, rng, 0.4)
    f.mug(4.4, -2.6, G + 0.75)
    f.fallen_chair(3.4, -2.1, G, 0.8)
    f.boxes(6.4, -2.2, G, rng, 0.8, 0.7, 5)
    f.litter(4.8, -3.9, G, "papers", 1.3, 1.0)
    f.lamp(4.2, -3.2, G, on=True)
    # upper floor: council chamber (existing table -0.2..5.4, 0.25..1.75; rack -4.6..-1.4, 4.75..5.1)
    # and mayor's office carved out in back-right (2.6..6.95, -5.15..-1.5)
    y = UP
    f.wall((2.6, -5.15), (2.6, -1.5), y, [(-3.9, -2.6)], CREAM)
    f.wall((2.6, -1.5), (6.95, -1.5), y, (), CREAM)
    f.leaf(2.7, -2.1, y, "+x")
    f.paint(-6.95, 2.54, -5.15, 5.15, y, WINE, h=1.05, sides="we")
    f.carpet(2.6, 1.0, y, 7.6, 3.6, WINE)
    for u in (0.6, 2.0, 3.4, 4.8):
        f.sheets(u, 0.8 + 0.1 * (int(u) % 2), y + 0.75, 3, rng, 0.22)
        if int(u) in (0, 3):
            f.mug(u + 0.25, 1.3, y + 0.75, CREAM if u < 1 else RED)
    f.fallen_chair(1.8, 2.5, y, 1.4, WINE)
    f.fallen_chair(4.2, -0.5, y, 2.6, WINE)
    with f.put(6.2, 1.0, y, 0.7, 0.9, 1.15, W):    # the podium
        f.taper(0, 0, 0, 0.56, 1.08, 0.52, 0.68, 0.6, OAK)
        f.flat(0, 0.0, 1.11, 0.42, 0.28, PAPER, 0.1)
    f.seats(-3.9, 2.2, y, 0.0, 4, WINE)
    f.seats(-3.9, 0.8, y, 0.0, 4, WINE, gone=(2,))
    f.easel(-4.6, -1.2, y, 0.3, 1.6, notes=5, seed=12)
    f.goods(0.4, -4.9, y, 0.0, 2.4, "bookcase")
    f.words("tag_hear", 6.88, 3.8, y + 1.5, "-x", 2.0)
    f.curtains(6.88, -0.2, y, W, 2.0, WINE)
    f.curtains(-6.88, 2.6, y, E, 2.2, WINE)
    f.stain(3.5, 2.8, y, 1.1, 1.0)
    f.lamp(-3.2, 1.8, y, on=True)
    f.lamp(2.6, 1.0, y, on=True)
    f.lamp(4.8, 3.4, y, loose=True)
    # mayor's office (2.66..6.95, -5.15..-1.56), door at u=2.6, v=-3.9..-2.6 (keep clear!)
    f.carpet(4.8, -3.4, y, 3.2, 2.4, NAVY)
    f.desk(4.9, -3.8, y, 0.0, 1.6, 0.75, OAK)
    f.keyboard(5.3, -3.8, y + 0.75, S)
    f.sheets(4.5, -3.75, y + 0.75, 4, rng, 0.28)
    f.swivel(4.9, -4.55, y, 0.4, WINE)
    f.sofa(5.1, -2.05, y, S, 1.5, NAVY)
    f.cabinet(6.55, -3.2, y, W, 0, OAK)
    f.case(6.2, -4.6, y, 0.35, WINE)
    f.spilt_case(3.8, -2.1, y, 1.1, NAVY)
    f.lamp(4.8, -3.4, y, on=True)
    return [area("Svc_town_hall", f, [
        Space("lobby", -6.95, 6.95, -1.24, 5.15, G, True),
        Space("stair_hall", -6.95, 0.84, -4.05, -1.24, G),
        Space("records", 0.96, 6.95, -5.15, -1.36, G),
        Space("council_chamber", -6.95, 6.95, -4.05, 5.15, UP, True),
        Space("mayor_office", 2.66, 6.95, -5.15, -1.56, UP),
    ])]


def bus_station():
    f, rng = Civic(), np.random.default_rng(508)
    # existing: wall u=4.4 (v=-3.55..1.9, gap -0.4..0.8), counter (4.0..4.34,-3.3..-0.6),
    # desk (5.8..7.4,-3.15..-2.45), rack (7.2..7.7,-1.6..1.6),
    # benches (-6.4..-2.8,-1.12..-0.68), (-6.4..-2.8,1.28..1.72), (-3.3..-0.7,-3.22..-2.78), rack (-7.7..-5.6,-3.4..-3.0)
    f.paint(-7.75, 4.34, -3.55, 3.55, G, TEAL, sides="nw")
    f.paint(4.46, 7.75, -3.55, 1.9, G, TEAL, sides="ne")
    f.machine2(-7.32, 0.25, G, E, RED)
    f.machine2(-7.32, 2.4, G, E, BLUE)
    f.seats(2.0, 3.15, G, S, 3, TEAL, gone=(1,))
    f.seats(-3.2, 3.15, G, S, 3, TEAL)
    f.rope([(2.6, -2.5), (2.6, -1.2), (1.7, -1.2), (1.7, -2.5)], G, TEAL)
    f.easel(-0.4, -2.6, G, 0.1, 1.4, notes=4, seed=13)
    f.words("no_bus", 0.0, -3.48, G + 2.3, "+z", 2.2)
    f.pile(-5.2, -2.0, G, 1.5, 0.8, 5, rng)
    f.spilt_case(-1.6, 2.3, G, 0.5, WINE)
    f.case(-4.6, 0.35, G, 0.3, NAVY)
    f.tipped(-1.6, -1.2, G, -0.4, 1.3)
    f.boxes(5.4, 2.95, G, rng, 1.4, 0.7, 4)
    f.sheets(0.2, 1.1, G + 0.005, 5, rng, 0.7)
    f.mark(0.2, 1.1, G, 0.5)
    f.stain(-2.2, 0.2, G, 1.1, 1.0)
    # ticket office (4.46..7.75, -3.55..1.9)
    f.keyboard(4.2, -1.9, G + 1.1, W, True)
    f.sheets(4.2, -1.2, G + 1.1, 4, rng, 0.25)
    f.keyboard(6.3, -2.8, G + 0.75, S)
    f.sheets(6.9, -2.75, G + 0.75, 4, rng, 0.25)
    f.mug(6.6, -2.55, G + 0.75, RED)
    f.swivel(6.6, -1.9, G, S + 0.4, TEAL)
    f.cabinet(5.1, -3.22, G, 0.0, 0, SHADE)
    f.pallet_bed(6.2, 0.8, G, E, TEAL)
    f.mesh("radio", 7.3, G + 0.75, -2.75, W, 0.65, stop=False)
    f.boxes(5.8, -0.5, G, rng, 1.0, 0.6, 3)
    f.stain(5.6, -1.6, G, 0.9, 0.8)
    for u, v in ((-4.2, 0.2), (0.0, 0.4), (3.1, 2.2), (6.0, -1.2)):
        f.lamp(u, v, G, on=(u == 6.0), loose=(u == -4.2))
    return [area("Svc_bus_station", f, [
        Space("waiting_hall", -7.75, 4.34, -3.55, 3.55, G, True),
        Space("ticket_office", 4.46, 7.75, -3.55, 1.9, G),
    ])]


def school():
    f, rng = Civic(), np.random.default_rng(509)
    # ground: foyer (-1.84..1.84, -1.54..4.35), shelter (-9.75..-1.96, -1.54..4.35),
    # classroom (1.96..9.75, -1.54..4.35), corridor (-9.75..9.75, -3.25..-1.66)
    # keep corridor clear >= 1.2 m (no colliders inside v=-3.25..-1.66!)
    f.paint(-1.84, 1.84, -1.54, 4.35, G, SAGE, sides="we")
    f.desk(1.1, 1.6, G, W, 1.2, 0.65, OAK)
    f.sheets(1.1, 1.5, G + 0.75, 4, rng, 0.25)
    f.mug(1.25, 1.9, G + 0.75)
    f.swivel(1.5, 1.6, G, W + 0.2, SAGE)
    f.boxes(-1.35, 0.2, G, rng, 0.8, 0.7, 4)
    f.pile(-1.2, 2.6, G, 1.0, 0.8, 4, rng)
    f.notices(1.78, 0.2, G, W, ("poster_evac", "poster_strain", "timetable"), 1.2)
    f.words("shelter", 0.0, -4.28, G + 2.35, "+z", 2.6)
    f.stain(-0.2, 1.2, G, 1.0, 1.0)
    f.lamp(0.0, 1.6, G, on=True)
    # ground west: shelter room (existing cots at -3.85..-2.95,2..4; -5.5..-4.6,0.6..2.6; -7.15..-6.25,2..4)
    f.pallet_bed(-8.2, 2.8, G, 0.0, KHAKI)
    f.pallet_bed(-8.2, -0.1, G, E, BLUE)
    f.screen(-4.2, 0.8, 2.6, G, SKY)
    f.trolley2(-5.4, -1.0, G, 0.2)
    f.goods(-9.5, 0.8, G, E, 2.2)
    f.boxes(-6.8, -1.05, G, rng, 1.1, 0.6, 4)
    f.spilt_case(-3.1, -0.1, G, 0.7, WINE)
    f.drip(-3.0, 1.5, G)
    f.stain(-5.6, 0.0, G, 1.1, 1.0)
    f.lamp(-5.6, 1.4, G, loose=True)
    # ground east: classroom (existing desks u=3.1..3.7, 4.75..5.35, 6.4..7.0; v=-0.1..3.7)
    f.desk(8.5, 1.8, G, W, 1.3, 0.65, OAK)
    f.books(8.5, 1.5, G + 0.75, 3, rng)
    f.mug(8.4, 2.1, G + 0.75, RED)
    f.swivel(9.2, 1.8, G, W, GREEN)
    f.goods(5.6, -1.32, G, 0.0, 2.4, "bookcase")
    f.coats(8.2, -1.32, G, 0.0, 4)
    f.fallen_chair(4.3, 0.4, G, 1.1, BLUE)
    f.boxes(2.8, 3.85, G, rng, 0.9, 0.55, 3)
    f.sheets(5.6, 1.6, G + 0.005, 5, rng, 0.6)
    f.mark(5.6, 1.6, G, 0.4)
    f.lamp(5.6, 1.4, G, on=True)
    # ground corridor (stair at -8.75..-4.55, -4.35..-3.35; lockers 4.6..9.6,-4.32..-3.82)
    f.sink(-1.6, -4.08, G, 0.0)
    f.bench(1.6, -4.08, G, 2.0, "x", OAK)
    f.notices(-2.8, -4.3, G, 0.0, ("timetable", "poster_missing", "poster_strain"), 1.3)
    f.notices(2.8, -4.3, G, 0.0, ("poster_evac", "poster_zone"), 0.9)
    f.spilt_case(3.8, -3.95, G, 0.4, OCHRE)
    f.sheets(-0.4, -2.4, G + 0.005, 5, rng, 0.6)
    f.mark(-0.4, -2.4, G, 0.45)
    f.stain(0.4, -2.5, G, 1.0, 0.8)
    for u in (-6.0, 0.0, 6.0):
        f.lamp(u, -2.5, G, on=(u == 0.0), loose=(u == 6.0))
    # upper floor: two classrooms (existing desks u=-7..-3.1 and 3.1..7.0)
    y = UP
    for side, (a0, a1, u_desk, u_book, u_coat) in enumerate(((-9.75, -0.06, -8.5, -5.8, -1.6), (0.06, 9.75, 8.5, 5.8, 8.1))):
        yaw_d = E if side == 0 else W
        f.desk(u_desk, 1.8, y, yaw_d, 1.3, 0.65, OAK)
        f.books(u_desk, 1.55, y + 0.75, 3, rng)
        f.sheets(u_desk, 2.05, y + 0.75, 4, rng, 0.25)
        f.swivel(u_desk - (0.7 if side == 0 else -0.7), 1.8, y, yaw_d, GREEN if side else BLUE)
        f.goods(u_book, -1.32, y, 0.0, 2.4, "bookcase")
        f.coats(u_coat, -1.32, y, 0.0, 3)
        f.fallen_chair(-4.4 if side == 0 else 4.2, 0.6, y, 0.9 + side, RED if side else GREEN)
        f.boxes(-1.3 if side == 0 else 2.2, 3.8, y, rng, 0.9, 0.55, 3)
        f.sheets(-5.2 if side == 0 else 5.2, 2.0, y + 0.005, 5, rng, 0.5)
        f.mark(-5.2 if side == 0 else 5.2, 2.0, y, 0.4)
        f.lamp(-5.0 if side == 0 else 5.0, 1.4, y, on=(side == 1), loose=(side == 0))
    f.sink(-1.6, -4.08, y, 0.0)
    f.bench(1.6, -4.08, y, 2.0, "x", OAK)
    f.notices(1.6, -4.3, y, 0.0, ("timetable", "poster_strain"), 0.9)
    f.sheets(4.0, -2.5, y + 0.005, 5, rng, 0.6)
    f.mark(4.0, -2.5, y, 0.45)
    f.sheets(0.2, -2.5, y + 0.005, 4, rng, 0.5)
    f.mark(0.2, -2.5, y, 0.45)
    f.stain(-1.8, -2.5, y, 1.0, 0.9)
    for u in (-6.0, 0.0, 6.0):
        f.lamp(u, -2.5, y, on=(u == -6.0))
    return [area("Svc_school", f, [
        Space("foyer", -1.84, 1.84, -1.54, 4.35, G),
        Space("corridor_0", -9.75, 9.75, -3.25, -1.66, G),
        Space("shelter_room", -9.75, -1.96, -1.54, 4.35, G),
        Space("classroom_0", 1.96, 9.75, -1.54, 4.35, G),
        Space("corridor_1", -9.75, 9.75, -3.25, -1.66, UP),
        Space("classroom_1w", -9.75, -0.06, -1.54, 4.35, UP),
        Space("classroom_1e", 0.06, 9.75, -1.54, 4.35, UP),
    ])]


def post_office():
    f, rng = Civic(), np.random.default_rng(510)
    # existing: wall v=-1.2 (gap -0.6..0.6), counter (1.0..4.4,0.6..1.15), PO boxes (-4.5..-1.0,-1.1..-0.6),
    # table (-3.9..-2.9,1.8..3.4); back racks (-4.5..-1.6,-3.9..-3.5) & (1.2..4.4,-3.9..-3.5), table (2.2..4.2,-2.45..-1.55)
    f.paint(-4.55, 4.55, -1.14, 3.95, G, WINE, h=1.05, sides="we")
    f.paint(-4.55, 4.55, -3.95, -1.26, G, CREAM, h=1.05, sides="nwe")
    f.keyboard(2.0, 0.85, G + 1.1, S, True)
    f.sheets(3.2, 0.85, G + 1.1, 5, rng, 0.3)
    f.mug(3.9, 0.8, G + 1.1, RED)
    f.swivel(2.6, 0.0, G, 0.2, WINE)
    f.rope([(1.4, 2.3), (2.6, 2.3), (3.8, 2.3)], G, WINE)
    f.sheets(-3.4, 2.6, G + 1.0, 5, rng, 0.3)
    f.notices(-1.7, 3.88, G, S, ("poster_missing", "poster_evac", "timetable"), 1.2)
    f.notices(1.9, 3.88, G, S, ("poster_zone", "poster_strain"), 0.8)
    f.boxes(3.95, 3.25, G, rng, 1.0, 0.7, 4)
    f.fallen_chair(-1.9, 2.2, G, 1.3, WINE)
    f.sheets(-1.1, 1.4, G + 0.005, 6, rng, 0.6)
    f.mark(-1.1, 1.4, G, 0.45)
    f.words("enquiries", 2.7, -1.13, G + 2.2, "+z", 1.8)
    f.lamp(-2.0, 1.4, G)
    f.lamp(2.4, 2.0, G, on=True)
    # sorting room
    f.trolley2(-2.2, -2.5, G, 0.2)
    f.boxes(-3.9, -2.4, G, rng, 0.9, 0.7, 5)
    f.boxes(1.5, -2.9, G, rng, 0.8, 0.6, 4)
    f.sheets(3.5, -2.0, G + 0.75, 5, rng, 0.3)
    f.mug(2.5, -1.9, G + 0.75)
    f.cabinet(-0.8, -3.58, G, 0.0, 1, SHADE)
    f.stain(0.4, -2.2, G, 0.9, 0.9)
    f.lamp(-1.8, -2.6, G, loose=True)
    f.lamp(2.4, -2.6, G, on=True)
    return [area("Svc_post_office", f, [
        Space("public_hall", -4.55, 4.55, -1.14, 3.95, G),
        Space("sorting_room", -4.55, 4.55, -3.95, -1.26, G),
    ])]


def library():
    f, rng = Civic(), np.random.default_rng(511)
    # existing: stacks u=2.0,3.7,5.4 (-3.8..0.4); wall racks (-6.7..-1.2,-4.1..-3.75) & (-6.7..-6.35,0.6..3.8)
    # counter (1.6..4.4,2.2..2.8), table (-4.0..-2.0,2.3..3.3), hideout wall (-4.4,-3.7..-0.6)
    f.paint(-6.75, 6.75, -4.15, 4.15, G, SAGE, h=1.0, sides="ew")
    f.carpet(-3.0, 2.8, G, 3.4, 2.2, WINE)
    f.keyboard(2.2, 2.5, G + 1.1, S, True)
    f.books(3.5, 2.5, G + 1.1, 4, rng)
    f.mug(4.0, 2.45, G + 1.1, CREAM)
    f.swivel(3.0, 1.55, G, 0.3, SAGE)
    f.books(-3.4, 2.8, G + 0.75, 4, rng)
    f.books(-2.6, 2.9, G + 0.75, 3, rng)
    f.desk(-1.6, -1.4, G, E, 1.8, 0.8, OAK)
    f.books(-1.6, -1.0, G + 0.75, 3, rng)
    f.sheets(-1.5, -1.7, G + 0.75, 4, rng, 0.25)
    f.chair(-2.3, -1.4, G, E + 0.2, colour=SAGE)
    f.chair(-0.9, -1.6, G, W, colour=SAGE)
    f.cabinet(0.4, -3.75, G, 0.0, 2, OAK)    # card catalogue
    f.sofa(5.6, 3.2, G, W, 1.5, SAGE)
    f.dining(5.1, 2.2, G, 0.4, OAK)
    f.mesh("plant", 6.2, G, 1.4, 0.4)
    f.trolley2(2.85, -1.2, G, E, kit=False)
    f.fallen_chair(0.8, 1.8, G, 0.7, SAGE)
    f.goods(6.48, -1.6, G, W, 3.2, "bookcase")
    f.notices(0.0, 4.08, G, S, ("poster_missing", "poster_evac"), 0.8)
    # west reading corner (-6.75..-4.34, -0.5..4.15)
    f.sofa(-5.2, 2.4, G, W, 1.1, WINE)
    f.boxes(-5.7, 3.65, G, rng, 0.9, 0.6, 3)
    f.sheets(-5.2, 1.1, G + 0.005, 5, rng, 0.5)
    f.mark(-5.2, 1.1, G, 0.4)
    # survivor hideout (-6.75..-4.46, -3.75..-0.5)
    f.pallet_bed(-5.6, -2.5, G, 0.05, SAGE)
    f.boxes(-6.15, -1.1, G, rng, 0.9, 0.6, 4)
    f.case(-5.2, -0.9, G, 0.4, NAVY)
    f.pot(-5.1, -3.2, G, 0.14, 0.18)
    f.bottle(-4.85, -3.1, G, GREEN)
    f.stain(-5.5, -1.5, G, 0.9, 0.8)
    for u, v in ((-5.4, -2.2), (-2.6, 2.2), (3.0, -1.2), (3.0, 2.2)):
        f.lamp(u, v, G, on=(u == -5.4 or (u == 3.0 and v > 0)), loose=(u == -2.6))
    return [area("Svc_library", f, [
        Space("reading_hall", -4.34, 6.75, -4.15, 4.15, G, True),
        Space("survivor_hide", -6.75, -4.46, -3.75, -0.5, G),
        Space("west_reading", -6.75, -4.34, -0.5, 4.15, G),
    ])]


def supermarket():
    f, rng = Civic(), np.random.default_rng(512)
    # existing: aisles u=-8.2,-5.0,5.0,8.2 (-3.9..1.6), mid u=-2.0,1.9 (-3.9..0.4),
    # freezers (-10.6..-1.6,-6.2..-5.5), wall stub (2.4,-6.25..-4.7), tills u=-6.0,-3.9,3.9,6.0 (2.9..4.9)
    f.wall((2.4, -4.7), (10.75, -4.7), G, [(2.8, 4.2)], PALE)
    f.leaf(4.7, -4.64, G, "+z", "door_steel")
    f.paint(-10.75, 10.75, -4.64, 6.25, G, RED, h=0.95, sides="ew")
    f.goods(-10.45, -1.2, G, E, 4.8)
    f.goods(10.45, -1.2, G, W, 4.8)
    f.fridge(-10.35, 3.6, G, E)
    f.fridge(10.35, 3.6, G, W)
    f.machine2(-9.6, 5.75, G, S, RED)
    f.machine2(9.6, 5.75, G, S, BLUE)
    for u in (-6.0, -3.9, 3.9, 6.0):
        f.keyboard(u, 3.9, G + 0.92, S)
        f.stool(u + 0.55 * (1 if u < 0 else -1), 4.0, G, 0.55)
    f.boxes(-7.6, 5.6, G, rng, 1.3, 0.7, 4)
    f.boxes(7.8, 5.6, G, rng, 1.3, 0.7, 4)
    f.tipped(0.0, 2.2, G, 0.25, 1.3)
    f.pile(1.7, 3.8, G, 1.2, 0.7, 4, rng)
    f.fall(0.0, -1.4, G, 1.5, 0.4)
    f.words("tag_out", 7.2, -4.63, G + 1.5, "+z", 2.0)
    f.stain(-1.8, -4.6, G, 1.2, 1.2)
    f.stain(3.6, 1.8, G, 1.1, 1.0)
    for u in (-6.8, -2.0, 2.0, 6.8):
        for v in (-1.2, 3.2):
            f.lamp(u, v, G, on=(u == 2.0 and v < 0), loose=(u == -2.0 and v > 0))
    # back freezers (-10.75..2.34, -6.25..-4.64): extra fridge & pallets keeping walk (-3.5,-4.7)->(0,-4.7) clear
    f.boxes(-8.8, -5.0, G, rng, 1.1, 0.6, 3)
    f.lamp(-5.0, -5.2, G)
    # stock room (2.46..10.75, -6.25..-4.76): keep wall slim so 1.0 m+ path reaches the back
    f.goods(8.6, -6.02, G, 0.0, 3.2, d=0.35)
    f.goods(5.5, -6.02, G, 0.0, 1.8, d=0.35)
    f.sheets(5.5, -5.8, G + 0.75, 4, rng, 0.25)
    f.boxes(10.1, -5.85, G, rng, 0.9, 0.45, 4)
    f.lamp(6.4, -5.5, G, on=True)
    return [area("Svc_supermarket", f, [
        Space("front_aisles", -10.75, 10.75, -4.64, 6.25, G, True),
        Space("back_freezers", -10.75, 2.34, -6.25, -4.64, G),
        Space("stock_room", 2.46, 10.75, -6.25, -4.76, G),
    ])]


def substation():
    f, rng = Civic(), np.random.default_rng(513)
    # switch house sits at u=-7.55..-3.25, v=1.25..4.75, door (-5.4, 4.75)
    # existing: switchgear (-7.5..-4.4, 1.28..1.75), desk (-4.2..-3.4, 2.2..3.4)
    f.paint(-7.55, -3.25, 1.25, 4.75, G, SHADE, h=1.0, sides="ew")
    f.carpet(-5.95, 2.15, G, 2.6, 0.75, BLACK)    # rubber insulating mat
    f.closet(-7.22, 3.2, G, E, 2, SHADE, (1,))
    f.mesh("toolbox", -3.8, G + 0.75, 2.45, 0.3, stop=False)
    f.keyboard(-3.8, 3.0, G + 0.75, W, True)
    f.sheets(-3.8, 2.75, G + 0.75, 3, rng, 0.2)
    f.mug(-3.6, 3.2, G + 0.75)
    f.m.drum(P, -6.7, 4.25, G, G + 0.55, 0.36, OAK, 8)    # cable drum
    f.stop(-7.06, -6.34, 3.89, 4.61, G, G + 0.55)
    f.m.drum(P, -4.0, 4.2, G, G + 0.5, 0.17, ORANGE, 6, False, 0.03)
    f.mark(-4.0, 4.2, G, 0.15)
    f.extinguisher(-3.4, 4.3, G, W)
    f.words("voltage", -5.9, 1.77, G + 2.25, "+z", 1.8)
    f.m.beam(P, (-7.4, G + 2.55, 1.6), (-3.4, G + 2.55, 1.6), 0.1, STEEL, 4)
    f.stain(-5.8, 2.2, G, 0.8, 0.8)
    f.lamp(-5.4, 3.0, G, on=True)
    return [area("Svc_substation", f, [Space("switch_house", -7.55, -3.25, 1.25, 4.75, G)], starts=[(-5.4, 4.15, G)])]


def waterworks():
    f, rng = Civic(), np.random.default_rng(514)
    # existing: pumps (-3.7..-1.3,-1.9..-0.7) & (0.7..3.1,-1.9..-0.7), rack (2.0..4.1,-3.15..-2.75),
    # panel (-4.15..-3.95, 0.4..2.8), table (2.7..3.9, 1.5..2.1)
    f.paint(-4.15, 4.15, -3.15, 3.15, G, BLUE, h=1.0, sides="ne")
    f.m.beam(P, (-3.6, G + 2.45, -1.3), (3.6, G + 2.45, -1.3), 0.22, SKY, 6)    # overhead pipe manifold
    for u in (-2.5, 1.9):
        f.m.drum(P, u, -1.3, G + 1.1, G + 2.45, 0.12, SKY, 6)
    f.m.drum(P, -3.55, -2.55, G, G + 0.9, 0.28, BLUE, 8)    # chemical drums
    f.m.drum(P, -2.9, -2.55, G, G + 0.9, 0.28, OCHRE, 8)
    f.stop(-3.83, -2.62, -2.83, -2.27, G, G + 0.9)
    f.worktop(-2.4, 1.7, G, 0.0, 1.5, 0.65, 0.88, STEEL)
    f.mesh("toolbox", -2.75, G + 0.88, 1.7, 0.2, stop=False)
    f.bottle(-1.95, 1.65, G + 0.88, GREEN)
    f.bottle(3.0, 1.8, G + 0.75, SKY)
    f.sheets(3.45, 1.8, G + 0.75, 4, rng, 0.22)
    f.mug(3.75, 1.7, G + 0.75)
    f.extinguisher(3.9, 0.4, G, W)
    f.m.drum(P, 0.9, 1.2, G, G + 0.72, 0.22, SHADE, 6)    # floor valve stand
    f.m.drum(P, 0.9, 1.2, G + 0.72, G + 0.78, 0.3, RED, 8)
    f.stop(0.65, 1.15, 0.95, 1.45, G, G + 0.78)
    f.words("boil", 0.0, -3.08, G + 2.25, "+z", 2.0)
    f.spill(-1.2, 0.4, G + 0.015, 1.6, 1.2, shade(SKY, 0.6))
    f.lamp(-1.8, 0.6, G, on=True)
    f.lamp(2.2, 0.6, G, loose=True)
    return [area("Svc_waterworks", f, [Space("pump_room", -4.15, 4.15, -3.15, 3.15, G)])]


# --- resorts & airport terminal ------------------------------------------------------------------

def palm_lodge():
    f, rng = Civic(), np.random.default_rng(515)
    # 1 floor, inside -8.75..8.75, -5.75..5.75, door (-1.3..1.3, 5.75)
    # existing: table (1.6..2.8, 4.85..5.6), shelf (8.2..8.73, -3.55..-1.65)
    # walk: (0, 5.15) -> (-8.25, -4.15)
    f.wall((-8.75, -1.55), (8.75, -1.55), G, [(-5.6, -4.3), (2.0, 3.3)], CREAM)
    f.wall((-1.15, -5.75), (-1.15, -1.55), G, (), CREAM)
    f.wall((-3.25, -1.55), (-3.25, 5.75), G, [(1.0, 2.8)], CREAM)
    f.leaf(-3.8, -1.49, G, "+z")
    f.leaf(3.8, -1.49, G, "+z")
    # lobby_lounge (-3.19..8.75, -1.49..5.75, hall=True)
    f.paint(-3.19, 8.75, -1.49, 5.75, G, SAGE, h=1.0, sides="ne")
    f.till(4.8, 0.2, G, 0.0, 2.8, 0.7, 1.05, OAK, PLY)
    f.keyboard(4.2, 0.2, G + 1.05, S)
    f.sheets(5.3, 0.2, G + 1.05, 4, rng, 0.25)
    f.swivel(4.8, -0.55, G, 0.2, SAGE)
    f.carpet(4.2, 3.2, G, 3.6, 2.6, OCHRE)
    f.sofa(4.2, 4.2, G, S, 2.0, SAGE)
    f.sofa(6.2, 3.0, G, W, 1.8, SANDY)
    f.dining(4.2, 2.8, G, 0.45, OAK)
    f.mesh("plant", 7.8, G, 4.9, 0.4)
    f.mesh("plant", -2.5, G, 4.9, 1.2)
    f.pile(7.4, 0.8, G, 1.4, 0.9, 5, rng)
    f.spilt_case(-1.6, 2.6, G, 0.5, TEAL)
    f.tipped(0.4, 1.0, G, 0.3, 1.4)
    f.stain(0.8, 2.6, G, 1.1, 1.0)
    f.lamp(2.0, 2.2, G, on=True)
    f.lamp(5.6, 2.4, G, on=True)
    # tiki_bar (-8.75..-3.31, -1.49..5.75)
    f.till(-5.8, 2.2, G, E, 3.0, 0.7, 1.05, OAK, SANDY)
    for v in (1.2, 2.2, 3.2):
        f.stool(-4.95, v, G, 0.72, OAK)
    for k in range(3):
        f.bottle(-5.8, 1.2 + 0.5 * k, G + 1.05, (GREEN, OCHRE, RED)[k])
    f.dining(-7.6, 4.0, G, 0.45, OAK)
    f.chair(-8.1, 4.0, G, E)
    f.dining(-7.6, 0.5, G, 0.45, OAK)
    f.fallen_chair(-7.0, 0.2, G, 0.8)
    f.goods(-8.45, 2.2, G, E, 2.6)
    f.lamp(-6.0, 2.2, G, loose=True)
    # back_office (-8.75..-1.21, -5.75..-1.61)
    f.desk(-3.2, -4.6, G, 0.0, 1.5, 0.7, OAK)
    f.keyboard(-2.8, -4.6, G + 0.75, S)
    f.swivel(-3.2, -5.25, G, 0.4, NAVY)
    f.cabinet(-1.6, -5.3, G, W, 1, SHADE)
    f.pallet_bed(-5.5, -4.8, G, E, SAGE)
    f.case(-6.6, -2.5, G, 0.3, WINE)
    f.stain(-5.6, -3.0, G, 0.9, 0.8)
    f.lamp(-4.8, -3.6, G)
    # staff_kitchen (-1.09..8.75, -5.75..-1.61)
    f.kitchen(4.2, -5.4, G, 0.0, 3.0, SANDY)
    f.fridge(6.2, -5.4, G, 0.0)
    f.boxes(0.2, -5.1, G, rng, 1.4, 0.7, 5)
    f.table(2.8, -3.4, G, 1.8, 0.8, 0.82, STEEL)
    f.pot(2.4, -3.4, G + 0.82)
    f.bottle(3.3, -3.3, G + 0.82, GREEN)
    f.boxes(7.6, -4.8, G, rng, 1.2, 0.7, 4)
    f.stain(2.8, -2.3, G, 1.0, 0.9)
    f.lamp(3.8, -3.6, G, on=True)
    return [area("Rs_palm_lodge", f, [
        Space("lobby_lounge", -3.19, 8.75, -1.49, 5.75, G, True),
        Space("tiki_bar", -8.75, -3.31, -1.49, 5.75, G),
        Space("back_office", -8.75, -1.21, -5.75, -1.61, G),
        Space("staff_kitchen", -1.09, 8.75, -5.75, -1.61, G),
    ])]


def villa():
    f, rng = Civic(), np.random.default_rng(516)
    # 2 floors, inside -6.75..6.75, -4.75..4.75, door (-1.3..1.3, 4.75), stair (-5.75..-1.55, -4.75..-3.75)
    # existing: table (1.6..2.8, 3.85..4.6) both floors; shelf (6.2..6.73,-2.55..-0.65) on G; bed (5.8..6.73,-2.55..-0.65) on UP
    f.wall((1.55, -4.75), (1.55, 2.4), G, [(0.0, 1.4)], CREAM)
    f.paint(-6.75, 1.49, -4.75, 4.75, G, SKY, h=0.95, sides="w")
    f.carpet(-2.6, 1.2, G, 3.6, 2.6, NAVY)
    f.sofa(-2.6, -0.4, G, 0.0, 2.0, LINEN)
    f.sofa(-4.6, 1.2, G, E, 1.6, SKY)
    f.dining(-2.6, 1.1, G, 0.48, OAK)
    f.mesh("plant", -6.0, G, 4.0, 0.2)
    f.case(-0.6, 2.8, G, 0.4, WINE)
    f.spilt_case(-1.6, 3.2, G, 0.9, NAVY)
    f.curtains(-6.68, 2.2, G, E, 2.0, SKY)
    f.tipped(-0.8, -1.6, G, 0.4, 1.2)
    f.stain(-1.8, -2.8, G, 1.0, 0.9)
    f.lamp(-2.6, 1.2, G, on=True)
    # kitchen_dining (1.61..6.75, -4.75..4.75)
    f.kitchen(4.2, -4.4, G, 0.0, 3.0, SKY)
    f.fridge(2.3, -4.4, G, 0.0)
    f.table(4.2, -0.8, G, 1.8, 0.9, 0.78, OAK)
    f.chair(3.7, -1.45, G, 0.1)
    f.chair(4.7, -0.15, G, S)
    f.bottle(4.0, -0.8, G + 0.78, GREEN)
    f.boxes(5.9, 3.6, G, rng, 1.1, 0.7, 4)
    f.lamp(4.2, 0.2, G, on=True)
    # upper floor: landing, master_suite (1.56..6.75,-4.75..4.75), guest_bedroom, bathroom
    y = UP
    f.wall((1.5, -4.75), (1.5, 4.75), y, [(-1.8, -0.5)], CREAM)
    f.wall((-6.75, 0.5), (1.44, 0.5), y, [(-4.2, -3.0), (-0.8, 0.4)], CREAM)
    f.wall((-1.75, 0.56), (-1.75, 4.75), y, (), CREAM)
    # landing (keep walk (-6.25,-3.15) -> (-0.85,-3.15) clear)
    f.carpet(-2.6, -1.5, y, 2.4, 1.6, SKY)
    f.sofa(-5.8, -1.6, y, E, 1.2, LINEN)
    f.goods(-1.95, 0.2, y, S, 1.4, "bookcase", d=0.35)
    f.dining(-2.8, -1.4, y, 0.4, OAK)
    f.boxes(0.9, -2.9, y, rng, 0.9, 0.6, 3)
    f.lamp(-2.6, -1.5, y, on=True)
    # master_suite (around existing bed 5.8..6.73,-2.55..-0.65 and table 1.6..2.8,3.85..4.6)
    f.carpet(4.2, 0.4, y, 3.2, 2.4, NAVY)
    f.nightstand(6.3, -3.1, y, W, OAK)
    f.wardrobe(4.2, -4.42, y, 0.0, 1.4, OAK)
    f.desk(2.2, -3.2, y, E, 1.4, 0.65, OAK)
    f.swivel(2.9, -3.2, y, W, NAVY)
    f.dining(4.4, -1.6, y, 0.45, OAK)
    f.sofa(4.2, 2.6, y, S, 1.8, LINEN)
    f.case(2.6, 1.4, y, 0.5, WINE)
    f.curtains(6.68, 1.8, y, W, 2.2, SKY)
    f.lamp(4.2, 0.4, y, on=True)
    # guest_bedroom (-6.75..-1.81, 0.56..4.75)
    f.divan(-5.3, 3.2, y, E, 1.4, SKY)
    f.wardrobe(-2.45, 4.4, y, S, 1.1, OAK, ajar=False)
    f.nightstand(-6.35, 1.6, y, E, OAK)
    f.carpet(-4.3, 2.6, y, 2.0, 1.6, SANDY)
    f.lamp(-4.3, 2.6, y)
    # bathroom (-1.69..1.44, 0.56..4.75)
    f.tub(-0.1, 4.35, y, S, 1.5)
    f.wc(1.12, 2.4, y, W)
    f.sink(-1.38, 2.4, y, E)
    f.stain(-0.2, 2.6, y, 0.9, 0.9)
    f.lamp(-0.2, 2.6, y, loose=True)
    return [area("Rs_villa", f, [
        Space("living_hall", -6.75, 1.49, -3.6, 4.75, G, True),
        Space("kitchen_dining", 1.61, 6.75, -4.75, 4.75, G),
        Space("landing", -6.75, 1.44, -3.6, 0.44, UP),
        Space("master_suite", 1.56, 6.75, -4.75, 4.75, UP),
        Space("guest_bedroom", -6.75, -1.81, 0.56, 4.75, UP),
        Space("bathroom", -1.69, 1.44, 0.56, 4.75, UP),
    ])]


def seaview_tower():
    f, rng = Civic(), np.random.default_rng(517)
    # 8 floors, inside -10.75..10.75, -6.75..6.75, door (-1.3..1.3, 6.75), stair (-9.75..-5.55, -6.75..-5.75)
    # existing: table (1.6..2.8, 5.85..6.6) all floors; shelf (10.2..10.73,-4.55..-2.65) f0; bed (9.8..10.73,-4.55..-2.65) f1..7
    # keep geometry lean across 8 floors!
    spaces = []
    # floor 0: lobby + back office + kitchen store
    f.wall((-10.75, -1.2), (10.75, -1.2), G, [(-7.0, -5.6), (0.0, 1.4), (5.5, 6.9)], CREAM)
    f.wall((-4.0, -6.75), (-4.0, -1.2), G, (), CREAM)
    f.wall((3.2, -6.75), (3.2, -1.2), G, (), CREAM)
    f.till(4.8, 1.8, G, 0.0, 3.2, 0.7, 1.05, NAVY, LINEN)
    f.keyboard(4.2, 1.8, G + 1.05, S)
    f.rope([(3.6, 3.6), (5.2, 3.6), (6.8, 3.6)], G, WINE)
    f.sofa(-5.2, 3.6, G, 0.0, 2.0, NAVY)
    f.sofa(-5.2, 0.6, G, S, 2.0, SKY)
    f.dining(-5.2, 2.1, G, 0.48, OAK)
    f.pile(8.6, 2.4, G, 1.5, 0.9, 5, rng)
    f.tipped(-1.2, 2.2, G, 0.25, 1.4)
    f.mesh("plant", -9.6, G, 5.6, 0.3)
    f.desk(0.0, -4.4, G, 0.0, 1.5, 0.7, OAK)
    f.swivel(0.0, -5.1, G, 0.2, NAVY)
    f.cabinet(2.6, -5.8, G, W, 1, SHADE)
    f.goods(-2.2, -6.45, G, 0.0, 2.4, d=0.38)
    f.boxes(-2.9, -2.5, G, rng, 1.1, 0.7, 4)
    f.bench(-9.4, -2.0, G, 2.0, "x", OAK)
    f.pile(-7.8, -4.1, G, 1.2, 0.8, 4, rng)
    f.kitchen(6.6, -6.4, G, 0.0, 3.0, STEEL)
    f.fridge(8.8, -6.4, G, 0.0)
    f.table(7.6, -3.4, G, 1.8, 0.8, 0.82, STEEL)
    f.boxes(5.0, -3.8, G, rng, 1.4, 0.8, 4)
    f.boxes(9.0, -1.9, G, rng, 1.3, 0.7, 4)
    f.stain(-1.8, 3.2, G, 1.1, 1.0)
    f.lamp(-4.0, 2.4, G, on=True)
    f.lamp(4.8, 2.4, G, on=True)
    spaces += [
        Space("lobby", -10.75, 10.75, -1.14, 6.75, G, True),
        Space("stair_foyer_0", -10.75, -4.06, -5.5, -1.26, G),
        Space("back_office", -3.94, 3.14, -6.75, -1.26, G),
        Space("kitchen_store", 3.26, 10.75, -6.75, -1.26, G),
    ]
    # floors 1..6: corridor + 2 guest rooms + east suite (lean props)
    pal = (NAVY, TEAL, WINE, SAGE, OCHRE, SKY)
    for k in range(1, 7):
        y = G + 3.0 * k
        col = pal[k - 1]
        f.wall((-10.75, -2.6), (3.6, -2.6), y, [(-7.4, -6.1), (-0.8, 0.5)], CREAM)
        f.wall((-3.6, -2.6), (-3.6, 6.75), y, (), CREAM)
        f.wall((3.6, -6.75), (3.6, 6.75), y, [(-4.8, -3.5)], CREAM)
        # corridor props along wall (keep straight lane clear from stair to suite door)
        f.trolley2(-2.2, -5.85, y, 0.0, kit=False)
        if k % 2:
            f.machine2(1.4, -6.3, y, 0.0, RED if k == 1 else BLUE)
        else:
            f.seats(0.6, -6.35, y, 0.0, 3, col)
        for cu in (-7.2, -3.6, -0.4, 2.2):
            f.mark(cu, -4.2, y, 0.35)
        f.seats(-9.8, -3.0, y, S, 2, col)
        f.seats(-3.4, -3.0, y, S, 2, col)
        # west guest room (-10.75..-3.66, -2.54..6.75)
        f.divan(-9.4, 2.6, y, E, 1.4, col, bare=(k == 5))
        f.nightstand(-10.35, 1.5, y, E, OAK, False)
        f.desk(-6.8, -0.6, y, 0.0, 1.4, 0.65, OAK)
        f.chair(-6.8, -1.25, y, 0.2)
        f.wardrobe(-4.0, 2.8, y, W, 1.1, OAK, ajar=(k % 2 == 0))
        f.sofa(-6.8, 5.4, y, S, 1.6, col)
        f.dining(-6.8, 2.6, y, 0.44, OAK)
        f.case(-9.6, -0.8, y, 0.3, WINE)
        if k == 4:
            f.pallet_bed(-5.2, -0.4, y, 0.2, KHAKI)
        if k == 6:
            f.bodybag(-7.0, 1.2, y, E)
        # middle guest room (-3.54..3.54, -2.54..6.75; avoid table 1.6..2.8, 5.85..6.6)
        f.divan(-2.2, 2.6, y, E, 1.4, col, bare=(k == 3))
        f.nightstand(-3.15, 1.5, y, E, OAK, False)
        f.desk(1.4, -0.6, y, 0.0, 1.4, 0.65, OAK)
        f.chair(1.4, -1.25, y, 0.2)
        f.wardrobe(3.2, 2.8, y, W, 1.1, OAK, ajar=(k % 2 == 1))
        f.dining(0.2, 2.6, y, 0.44, OAK)
        f.sofa(-0.4, 5.0, y, S, 1.6, col)
        # east suite (3.66..10.75, -6.75..6.75; existing bed 9.8..10.73,-4.55..-2.65)
        f.kitchen(7.2, -6.35, y, 0.0, 2.4, col)
        f.table(7.2, -2.4, y, 1.6, 0.8, 0.76, OAK)
        f.chair(6.2, -2.4, y, E)
        f.sofa(7.2, 3.6, y, S, 1.8, col)
        f.dining(7.2, 1.4, y, 0.44, OAK)
        f.wardrobe(4.1, 2.4, y, E, 1.2, OAK, ajar=False)
        f.wc(10.4, 5.8, y, W)
        f.sink(9.4, 6.4, y, S, False)
        f.lamp(0.0, -4.1, y, on=(k % 2 == 0))
        f.lamp(-6.8, 2.6, y)
        f.lamp(0.2, 2.6, y)
        f.lamp(7.2, 0.4, y)
        spaces += [
            Space(f"corridor_{k}", -10.75, 3.54, -5.5, -2.66, y),
            Space(f"room_w_{k}", -10.75, -3.66, -2.54, 6.75, y),
            Space(f"room_m_{k}", -3.54, 3.54, -2.54, 6.75, y),
            Space(f"suite_e_{k}", 3.66, 10.75, -6.75, 6.75, y, True),
        ]
    # floor 7: sky lounge + penthouse
    y = G + 21.0
    f.wall((3.6, -6.75), (3.6, 6.75), y, [(-4.8, -3.5)], CREAM)
    f.till(-5.5, 0.4, y, 0.0, 3.6, 0.7, 1.05, NAVY, OAK)
    f.dining(-6.8, 3.8, y, 0.48, OAK)
    f.dining(-2.4, 3.8, y, 0.48, OAK)
    f.dining(0.2, 0.8, y, 0.48, OAK)
    f.dining(-1.8, -4.0, y, 0.48, OAK)
    f.dining(1.4, -3.2, y, 0.48, OAK)
    f.dining(-6.8, -3.0, y, 0.48, OAK)
    f.sofa(-9.0, -3.0, y, E, 1.8, NAVY)
    f.sofa(-2.4, -1.8, y, 0.0, 2.0, NAVY)
    f.tipped(-0.8, 3.2, y, 0.4, 1.3)
    f.kitchen(7.2, -6.35, y, 0.0, 2.4, WINE)
    f.table(7.2, -2.2, y, 1.6, 0.8, 0.76, OAK)
    f.sofa(7.2, 3.2, y, S, 2.0, WINE)
    f.dining(7.2, 1.0, y, 0.48, OAK)
    f.wardrobe(4.1, 2.6, y, E, 1.3, OAK)
    f.lamp(-3.2, 1.6, y, on=True)
    f.lamp(7.2, 0.0, y, on=True)
    spaces += [
        Space("sky_lounge", -10.75, 3.54, -5.5, 6.75, y, True),
        Space("penthouse", 3.66, 10.75, -6.75, 6.75, y, True),
    ]
    return [area("Rs_seaview_tower", f, spaces)]


def terminal():
    f, rng = Civic(), np.random.default_rng(518)
    # 2 floors, inside -15.75..15.75, -7.75..7.75, door (-1.5..1.5, 7.75), stair (-14.75..-10.55, -7.75..-6.75)
    # existing: table (1.8..3.0, 6.85..7.6) both floors; shelf (15.2..15.73,-5.55..-3.65) G; bed (14.8..15.73,-5.55..-3.65) UP
    # ground: concourse (-15.75..15.75,-1.14..7.75), baggage_claim (-10.0..8.74,-7.75..-1.26),
    #         stair_wing_0 (-15.75..-10.06,-6.5..-1.26), security_office (8.86..15.75,-7.75..-1.26)
    f.wall((-15.75, -1.2), (15.75, -1.2), G, [(-13.5, -12.0), (-2.0, -0.4), (11.2, 12.6)], PALE)
    f.wall((-10.0, -7.75), (-10.0, -1.2), G, [(-5.4, -4.0)], PALE)
    f.wall((8.8, -7.75), (8.8, -1.2), G, (), PALE)
    # concourse check-in desks & seating
    for u in (-11.2, -7.0, 6.6, 10.8):
        f.till(u, 0.9, G, 0.0, 2.8, 0.7, 1.05, BLUE, PALE)
        f.keyboard(u - 0.6, 0.9, G + 1.05, S)
    f.rope([(-12.6, 2.7), (-10.2, 2.7), (-7.8, 2.7), (-5.4, 2.7)], G, BLUE)
    f.rope([(5.2, 2.7), (7.6, 2.7), (10.0, 2.7), (12.4, 2.7)], G, BLUE)
    for u in (-8.5, 8.5):
        f.seats(u, 5.2, G, S, 4, BLUE, gone=(1,) if u < 0 else ())
    f.pile(-3.8, 5.6, G, 1.6, 0.9, 5, rng)
    f.pile(4.6, 5.8, G, 1.6, 0.9, 5, rng)
    f.spilt_case(-1.8, 3.8, G, 0.5, WINE)
    f.tipped(2.4, 3.2, G, 0.2, 1.4)
    f.machine2(-15.2, 4.6, G, E, RED)
    f.machine2(15.2, 4.6, G, W, BLUE)
    f.till(-13.8, 5.8, G, E, 2.4, 0.7, 1.05, OCHRE, PLY)    # coffee kiosk
    f.easel(0.0, 2.2, G, 0.0, 1.8, notes=5, seed=18)
    f.words("evac", 3.2, -1.12, G + 2.1, "+z", 2.6)
    f.stain(-3.0, 1.8, G, 1.2, 1.1)
    # baggage claim: central carousel loop + lost-luggage desk
    with f.put(-0.8, -4.6, G, 6.2, 2.0, 0.62, 0.0):
        f.block(0, 0, 0, 6.2, 0.52, 2.0, SHADE)
        f.block(0, 0.52, 0, 6.2, 0.1, 1.85, BLACK)
    f.pile(-0.8, -4.6, G + 0.62, 5.4, 1.4, 7, rng, stop=False)
    f.rope([(-4.5, -2.5), (-1.5, -2.5), (1.5, -2.5), (4.5, -2.5)], G, BLUE)
    f.seats(-6.4, -6.2, G, 0.0, 4, BLUE)
    f.desk(6.2, -5.8, G, W, 1.6, 0.7, OAK)
    f.swivel(7.0, -5.8, G, W, NAVY)
    # stair_wing_0 (-15.75..-10.06, -6.5..-1.26)
    f.bench(-14.6, -3.6, G, 2.0, "z", OAK)
    f.pile(-11.4, -2.5, G, 1.2, 0.8, 4, rng)
    # security office (8.86..15.75, -7.75..-1.26)
    f.desk(11.4, -5.4, G, 0.0, 1.6, 0.7, STEEL)
    f.keyboard(11.8, -5.4, G + 0.75, S, True)
    f.swivel(11.4, -6.1, G, 0.3, NAVY)
    f.closet(14.8, -2.0, G, W, 3, NAVY, (1,))
    f.pallet_bed(10.2, -3.6, G, E, NAVY)
    f.goods(12.8, -7.45, G, 0.0, 2.8)
    for u in (-10.0, -2.0, 6.0, 12.0):
        f.lamp(u, 3.2, G, on=(u in (-2.0, 6.0)), loose=(u == -10.0))
        f.lamp(u, -4.4, G, on=(u == 12.0))
    # upper floor: gate_lounge, duty_free, airside_corridor, crew_lounge
    y = UP
    f.wall((-15.75, -1.2), (8.8, -1.2), y, [(-11.0, -9.5), (-3.0, -1.6), (3.8, 5.2)], PALE)
    f.wall((-6.0, -1.2), (-6.0, 7.75), y, [(1.6, 3.2)], PALE)
    f.wall((8.8, -7.75), (8.8, 7.75), y, [(-5.0, -3.6)], PALE)
    for v in (1.6, 4.2):
        f.seats(-1.2, v, y, 0.0, 5, BLUE)
        f.seats(4.2, v, y, 0.0, 5, BLUE, gone=(2,) if v > 3 else ())
    f.till(1.4, 1.4, y, S, 2.0, 0.7, 1.05, BLUE, PALE)    # gate podium
    f.wheelchair(6.8, 4.6, y, 0.8)
    f.tipped(-4.2, 4.4, y, 0.3, 1.3)
    f.pile(-2.0, 6.2, y, 1.5, 0.8, 4, rng)
    # duty free (-15.75..-6.06, -1.14..7.75)
    f.goods(-15.45, 2.6, y, E, 4.4)
    f.goods(-11.0, 0.8, y, 0.0, 2.8)
    f.goods(-11.0, 4.4, y, 0.0, 2.8)
    f.table(-13.4, 2.6, y, 0.9, 2.2, 0.78, OAK)
    f.table(-10.8, 2.6, y, 2.4, 0.9, 0.78, OAK)
    f.boxes(-8.2, 0.6, y, rng, 1.1, 0.7, 3)
    f.till(-7.8, 5.8, y, S, 2.2, 0.7, 1.05, WINE, PALE)
    f.boxes(-13.8, 6.6, y, rng, 1.4, 0.8, 4)
    # airside corridor (-15.75..8.74, -6.5..-1.26)
    f.pallet_bed(-6.2, -5.2, y, E, NAVY)
    f.pallet_bed(-2.4, -5.2, y, E, KHAKI)
    f.pallet_bed(-11.8, -3.2, y, E, SAGE)
    f.seats(-7.2, -2.6, y, S, 4, BLUE)
    f.seats(-1.2, -2.6, y, S, 4, BLUE)
    f.machine2(1.4, -6.2, y, 0.0, RED)
    f.seats(5.6, -5.8, y, 0.0, 4, BLUE)
    f.fall(2.2, -3.6, y, 1.6, 0.2)
    # crew lounge (8.86..15.75, -7.75..7.75, existing bed 14.8..15.73,-5.55..-3.65)
    f.kitchen(12.2, 7.4, y, S, 2.8, NAVY)
    f.fridge(10.0, 7.4, y, S)
    f.closet(9.2, 2.2, y, E, 4, NAVY, (2,))
    f.table(12.6, 1.2, y, 2.0, 0.9, 0.76, OAK)
    f.chair(11.4, 1.2, y, E)
    f.chair(13.8, 1.2, y, W)
    f.sofa(12.4, -2.4, y, S, 2.0, NAVY)
    f.dining(12.4, -4.0, y, 0.48, OAK)
    f.easel(14.8, -0.6, y, W, 1.5, notes=4, seed=19)
    f.wc(15.4, 5.2, y, W)
    f.sink(15.4, 6.2, y, W, False)
    for u in (-10.0, -2.0, 4.0, 12.2):
        f.lamp(u, 3.0, y, on=(u in (-2.0, 12.2)))
    return [area("Lm_terminal", f, [
        Space("concourse", -15.75, 15.75, -1.14, 7.75, G, True),
        Space("baggage_claim", -10.0, 8.74, -7.75, -1.26, G, True),
        Space("stair_wing_0", -15.75, -10.06, -6.5, -1.26, G),
        Space("security_office", 8.86, 15.75, -7.75, -1.26, G),
        Space("gate_lounge", -5.94, 8.74, -1.14, 7.75, UP, True),
        Space("duty_free", -15.75, -6.06, -1.14, 7.75, UP),
        Space("airside_corridor", -15.75, 8.74, -6.5, -1.26, UP, True),
        Space("crew_lounge", 8.86, 15.75, -7.75, 7.75, UP, True),
    ])]


MAKERS = [hospital, clinic, police, police_post, fire, fire_post,
          town_hall, bus_station, school, post_office, library, supermarket, substation, waterworks,
          palm_lodge, villa, seaview_tower, terminal]


def areas():
    return [a for make in MAKERS for a in make()]


def main():
    """Every walk that `furnish.py` lays must get round this furniture and into every room."""
    from furnish import tour
    by_host = {}
    for a in areas():
        by_host.setdefault(a.host, []).append(a)
    for host, mine in by_host.items():
        solid, walk = standing(host)
        legs = tour(host, [tuple(map(float, p)) for p in walk], [*solid, *(s for a in mine for s in a.solid)], [s for a in mine for s in a.spaces])
        print(f"{host}: {sum(a.model.triangles() for a in mine)} triangles, {sum(len(a.solid) for a in mine)} colliders, a walk of {len(legs)} legs")


if __name__ == "__main__":
    main()
