"""The insides of the town houses (R2), shops (R3), apartment blocks and old farmhouses.

Each host kind is dressed round the furniture it already has. A piece is built with its back at v = 0 and
its front toward +v, then set against a wall by `Home.put(u, v, y, facing, ...)`.
"""
from collections import Counter
from functools import lru_cache

import numpy as np

from add_blocks import BLOCKS, WOOD, block
from fix_buildings import EXPORT, FARM_FLOOR, FARM_ROOMS, farmhouse_layout, read_csv, to_local
from interiors.common import Area, Furnish, Space
from world_kit import DARK, METAL, tint
from world_landmarks import BLUE, GREEN, RED, SAND, TIMBER, WHITE

YAW = {"+z": 0.0, "+x": np.pi / 2, "-z": np.pi, "-x": -np.pi / 2}
FLIP = {"+x": "-x", "-x": "+x", "+z": "+z", "-z": "-z"}
CREAM, SAGE, BRICK, STEEL = tint(190, 180, 150), tint(112, 128, 106), tint(136, 78, 58), tint(150, 154, 152)
OAK, PINE, CARD, LINEN = tint(118, 84, 54), tint(158, 120, 78), tint(156, 124, 84), tint(176, 170, 154)
PLUM, MUSTARD, DENIM, OCHRE = tint(104, 62, 72), tint(168, 132, 62), tint(74, 92, 118), tint(142, 104, 58)
CHINA, SOOT, BARE = tint(172, 170, 158), tint(48, 46, 44), tint(140, 132, 116)
R = "RD_render"
LIT = (1.6, 1.55, 1.45)    # the goods picture is nearly black in a dark room


def shade(c, k):
    return tuple(v * k for v in c)


class Home(Furnish):
    """Household pieces, 20 to 150 triangles each."""

    def put(self, u, v, y, facing="+z", w=1.0, d=0.5, h=0.0):
        """The frame of a piece `w` wide and `d` deep whose back stands at (u, v); a collider if it has a height `h`."""
        c, s = np.cos(YAW[facing]), np.sin(YAW[facing])
        if h:
            ends = [(u + a * c + b * s, v - a * s + b * c) for a in (-w / 2, w / 2) for b in (0, d)]
            (u0, v0), (u1, v1) = np.min(ends, 0), np.max(ends, 0)
            self.stop(float(u0), float(u1), float(v0), float(v1), y, y + h)
        return self.m.at(u, y, v, YAW[facing])

    # --- the room itself

    def boards(self, u0, u1, v0, v1, y, colour=OAK, n=8):
        """A floor of wide planks over the bare foundation, which lies 10 cm under a kit house's own floor."""
        for k in range(n):
            a, b = v0 + (v1 - v0) * k / n, v0 + (v1 - v0) * (k + 1) / n
            self.m.quad(R, [(u0, y, b), (u1, y, b), (u1, y, a), (u0, y, a)], shade(colour, (0.62, 0.7, 0.56, 0.66, 0.6)[k % 5]))

    def rug(self, u, v, y, w=2.0, d=1.4, colour=PLUM, yaw=0.08, used=True):
        with self.m.at(u, y, v, yaw):
            for k, (a, c) in enumerate(((1.0, shade(colour, 0.7)), (0.86, colour), (0.5, shade(colour, 1.35)))):
                p, q, t = w / 2 * a, d / 2 * a, 0.014 + 0.004 * k
                self.m.quad(R, [(-p, t, q), (p, t, q), (p, t, -q), (-p, t, -q)], c)
        if used:
            self.marks.append((u - w / 2, u + w / 2, v - d / 2, v + d / 2, y))

    def frame(self, u, v, y, facing, w=0.6, h=0.45, colour=SAGE, tilt=0.0):
        """A picture on a wall: a frame, a mount and a dark shape in it."""
        with self.m.at(u, y, v, YAW[facing]):
            self.m.box(R, -w / 2, -h / 2, 0.0, w / 2, h / 2, 0.03, shade(WOOD, 1.4), "-z")
            p, q = w / 2 - 0.04, h / 2 - 0.04
            self.m.quad(R, [(-p, -q + tilt, 0.034), (p, -q - tilt, 0.034), (p, q - tilt, 0.034), (-p, q + tilt, 0.034)], LINEN)
            self.m.quad(R, [(-p * 0.7, -q * 0.7, 0.038), (p * 0.7, -q * 0.7, 0.038), (p * 0.5, q * 0.5, 0.038), (-p * 0.6, q * 0.3, 0.038)], colour)

    def lamp(self, u, v, top, colour=MUSTARD, drop=0.5):
        self.m.beam(R, (u, top - drop, v), (u + 0.02, top, v), 0.02, DARK, 3)
        self.m.drum(R, u, v, top - drop - 0.18, top - drop, 0.2, colour, 6, False, 0.07)
        self.m.drum(R, u, v, top - drop - 0.19, top - drop - 0.13, 0.05, WHITE, 4)

    def nailed(self, u, v, y, facing, w=2.7, h=1.8, n=4, seed=0):
        """Planks nailed over a window or door from the inside."""
        rng = np.random.default_rng(seed)
        with self.m.at(u, y, v, YAW[facing]):
            for k in range(n):
                t, lean = h * (k + 0.6) / n, rng.uniform(-0.14, 0.14)
                c = shade(PINE, rng.uniform(0.55, 1.0))
                a, b = -w / 2 - rng.uniform(0, 0.15), w / 2 + rng.uniform(0, 0.15)
                self.m.quad(R, [(a, t - 0.09 - lean, 0.05), (b, t - 0.09 + lean, 0.05), (b, t + 0.09 + lean, 0.05), (a, t + 0.09 - lean, 0.05)], c)
                self.m.quad(R, [(a, t + 0.09 - lean, 0.05), (b, t + 0.09 + lean, 0.05), (b, t + 0.09 + lean, 0.02), (a, t + 0.09 - lean, 0.02)], shade(c, 1.2))

    def curtain(self, u, v, y, facing, w=0.5, h=1.9, colour=OCHRE, folds=3):
        with self.m.at(u, y, v, YAW[facing]):
            for k in range(folds):
                a, b = (k / folds - 0.5) * w, ((k + 1) / folds - 0.5) * w
                p, q = (0.05, 0.13) if k % 2 else (0.13, 0.05)
                self.m.sheet(R, [(a, 0.1 + 0.05 * (k % 2), p), (b, 0.1 + 0.05 * (1 - k % 2), q), (b, h, q), (a, h, p)], shade(colour, 0.8 + 0.2 * (k % 2)))

    # --- small things

    def bottle(self, u, v, y, colour=GREEN, h=0.26):
        self.m.drum(R, u, v, y, y + h * 0.65, 0.04, colour, 4, False, 0.035)
        self.m.drum(R, u, v, y + h * 0.65, y + h, 0.035, shade(colour, 0.8), 4, False, 0.012)

    def tin(self, u, v, y, colour=STEEL, r=0.05, h=0.12):
        self.m.drum(R, u, v, y, y + h, r, colour, 6 if r > 0.06 else 4)

    def plate(self, u, v, y, colour=CHINA, food=None):
        self.m.drum(R, u, v, y, y + 0.02, 0.09, colour, 6, True, 0.13)
        if food:
            self.m.drum(R, u, v, y + 0.02, y + 0.05, 0.07, food, 4, True, 0.03)

    def book(self, u, v, y, yaw=0.3, colour=RED):
        with self.m.at(u, y, v, yaw):
            self.m.box(R, -0.09, 0, -0.13, 0.09, 0.04, 0.13, colour, "-y")

    def laid(self, u, v, y, n=2, seed=0):
        """A meal left on a table whose top is at `y`: plates, a pan, a tin."""
        tone = [CHINA, tint(120, 140, 150), CREAM][seed % 3]
        for k in range(n):
            s = 1 - 2 * (k % 2)
            self.plate(u + s * 0.5, v + 0.1 * s, y, tone, OCHRE if k else None)
        self.m.drum(R, u - 0.05, v - 0.06, y, y + 0.13, 0.13, SOOT, 6, False)
        a, b, c = u - 0.05, v - 0.06, 0.09
        self.m.quad(R, [(a - c, y + 0.09, b + c), (a + c, y + 0.09, b + c), (a + c, y + 0.09, b - c), (a - c, y + 0.09, b - c)], BRICK)
        self.tin(u - 0.28, v + 0.2, y, [RED, STEEL, MUSTARD][seed % 3])

    def carton(self, u, v, y, yaw=0.2, s=0.45, filled=True, colour=CARD):
        """An open box with its flaps out, no collider."""
        m, h = self.m, s * 0.75
        with m.at(u, y, v, yaw):
            m.box(R, -s / 2, 0, -s / 2, s / 2, h, s / 2, colour, "+y -y")
            for k in range(4):
                with m.at(0, 0, 0, k * np.pi / 2):
                    m.sheet(R, [(-s / 2, h, s / 2), (s / 2, h, s / 2), (s * 0.45, h + 0.08, s * 0.82), (-s * 0.45, h + 0.08, s * 0.82)], shade(colour, 1.2))
            m.quad(R, [(-s / 2, h * 0.7, s / 2), (s / 2, h * 0.7, s / 2), (s / 2, h * 0.7, -s / 2), (-s / 2, h * 0.7, -s / 2)], DENIM if filled else SOOT)
            if filled:
                m.box(R, -0.08, h * 0.7, -0.1, 0.06, h + 0.12, 0.02, CREAM, "-y")
        self.mark(u, v, y, s / 2)

    def suitcase(self, u, v, y, yaw=0.3, colour=BRICK):
        """Half packed, its lid up."""
        m = self.m
        with m.at(u, y, v, yaw):
            m.box(R, -0.35, 0, -0.22, 0.35, 0.18, 0.22, colour, "-y +y")
            m.quad(R, [(-0.35, 0.16, 0.22), (0.35, 0.16, 0.22), (0.35, 0.16, -0.22), (-0.35, 0.16, -0.22)], LINEN)
            m.sheet(R, [(-0.35, 0.18, -0.22), (0.35, 0.18, -0.22), (0.35, 0.58, -0.38), (-0.35, 0.58, -0.38)], colour)
            m.box(R, -0.28, 0.16, -0.12, 0.0, 0.24, 0.14, DENIM, "-y")
            m.box(R, 0.05, 0.16, -0.16, 0.3, 0.22, 0.12, PLUM, "-y")

    def fallen(self, u, v, y, yaw=0.0, colour=TIMBER):
        """A kitchen chair on its back."""
        m = self.m
        with m.at(u, y, v, yaw):
            m.box(R, -0.2, 0.0, 0.0, 0.2, 0.42, 0.04, colour)
            m.box(R, -0.2, 0.0, -0.44, 0.2, 0.04, 0.0, colour, "-y")
            for a in (-0.17, 0.17):
                for b in (0.05, 0.36):
                    m.beam(R, (a, b, 0.04), (a, b, 0.46), 0.035, DARK, 3)
        self.mark(u, v, y)

    def cloth(self, u, v, y, w, d, colour, drop=0.22):
        """A cloth over an existing table or bed whose top is at `y`, hanging unevenly at its ends."""
        m, p, q = self.m, w / 2, d / 2
        m.quad(R, [(u - p, y, v + q), (u + p, y, v + q), (u + p, y, v - q), (u - p, y, v - q)], colour)
        m.sheet(R, [(u - p, y - drop, v + q + 0.02), (u + p, y - drop * 0.6, v + q + 0.02), (u + p, y, v + q), (u - p, y, v + q)], shade(colour, 0.85))
        m.sheet(R, [(u + p, y - drop * 0.6, v - q - 0.02), (u - p, y - drop, v - q - 0.02), (u - p, y, v - q), (u + p, y, v - q)], shade(colour, 0.85))

    def bedding(self, u0, u1, v0, v1, y, head, colour=DENIM):
        """Pillow and a thrown-back blanket on a bed that is already there; `head` is the side of its pillow."""
        m, s = self.m, 1 if head == "+x" else -1
        uh, uf = (u1, u0) if s > 0 else (u0, u1)
        vm, dv = (v0 + v1) / 2, (v1 - v0) / 2
        for k in ((-0.5, 0.5) if dv > 0.7 else (0.0,)):
            with m.at(uh - s * 0.32, y, vm + k * dv, 0.12 * (1 + k)):
                m.box(R, -0.2, 0, -0.28, 0.2, 0.11, 0.28, LINEN, "-y")
        a, b, c = uh - s * 0.75, uh - s * 1.15, uf + s * 0.06
        q = [(a, y + 0.05, vm + dv), (c, y + 0.03, vm + dv), (c, y + 0.03, vm - dv), (b, y + 0.09, vm - dv)]
        m.quad(R, q if s < 0 else [q[1], q[0], q[3], q[2]], colour)
        for t in (1, -1):
            q = [(min(a, c), y - 0.25, vm + t * (dv + 0.03)), (max(a, c), y - 0.12, vm + t * (dv + 0.03)), (max(a, c), y + 0.05, vm + t * dv), (min(a, c), y + 0.05, vm + t * dv)]
            m.sheet(R, q if t > 0 else [q[1], q[0], q[3], q[2]], shade(colour, 0.8))

    # --- kitchens and bathrooms

    def kitchen(self, u, v, y, facing, w=2.4, colour=SAGE, shelf=True, seed=0):
        """Base units with a cooker and a sink, a shelf of what is left over them."""
        m, n = self.m, int(round(w / 0.6))
        with self.put(u, v, y, facing, w, 0.6, 0.92):
            a = -w / 2
            m.box(R, a, 0.08, 0.0, -a, 0.88, 0.56, colour, "-y -z +y")
            m.box(R, a - 0.0, 0.88, 0.0, -a, 0.92, 0.6, BARE, "-z")
            for k in range(n):
                p, q = a + k * w / n + 0.03, a + (k + 1) * w / n - 0.03
                if k == 0:    # the cooker
                    m.quad(R, [(p, 0.12, 0.575), (q, 0.12, 0.575), (q, 0.7, 0.575), (p, 0.7, 0.575)], CHINA)
                    m.quad(R, [(p + 0.08, 0.25, 0.58), (q - 0.08, 0.25, 0.58), (q - 0.08, 0.58, 0.58), (p + 0.08, 0.58, 0.58)], SOOT)
                    m.box(R, p, 0.92, 0.04, q, 0.94, 0.56, SOOT, "-y -z")
                    m.drum(R, p + 0.17, 0.2, 0.94, 1.1, 0.12, STEEL, 6, True)
                elif k == 1 + seed % 2 and n > 3:    # a door torn off, the cupboard empty
                    m.quad(R, [(p, 0.14, 0.565), (q, 0.14, 0.565), (q, 0.84, 0.565), (p, 0.84, 0.565)], SOOT)
                else:
                    m.box(R, p, 0.14, 0.56, q, 0.84, 0.58, shade(colour, 1.25), "-z -y")
                    m.quad(R, [(q - 0.1, 0.72, 0.6), (q - 0.04, 0.72, 0.6), (q - 0.04, 0.76, 0.6), (q - 0.1, 0.76, 0.6)], DARK)
            sink = a + (n - 1.0) * w / n    # basin and tap
            m.quad(R, [(sink - 0.26, 0.925, 0.5), (sink + 0.26, 0.925, 0.5), (sink + 0.26, 0.925, 0.1), (sink - 0.26, 0.925, 0.1)], shade(STEEL, 1.2))
            m.quad(R, [(sink - 0.2, 0.93, 0.44), (sink + 0.2, 0.93, 0.44), (sink + 0.2, 0.93, 0.16), (sink - 0.2, 0.93, 0.16)], SOOT)
            m.beam(R, (sink, 0.92, 0.06), (sink, 1.18, 0.07), 0.03, STEEL, 3)
            m.beam(R, (sink, 1.17, 0.06), (sink, 1.12, 0.26), 0.03, STEEL, 3)
            self.plate(sink - 0.42, 0.3, 0.92, CHINA, OCHRE)
            self.bottle(a + 0.72, 0.14, 0.92, [GREEN, RED, OCHRE][seed % 3])
            if shelf:
                m.box(R, a + 0.1, 1.45, 0.0, -a - 0.1, 1.48, 0.24, OAK, "-z")
                for k in range(4):
                    self.tin(a + 0.3 + k * (w - 0.7) / 4 + 0.05 * (k % 2), 0.12, 1.48, [RED, STEEL, MUSTARD, GREEN][(k + seed) % 4], 0.055, 0.12 + 0.05 * (k % 2))

    def fridge(self, u, v, y, facing, colour=CHINA, ajar=True):
        m = self.m
        with self.put(u, v, y, facing, 0.62, 0.62, 1.65):
            m.box(R, -0.3, 0.04, 0.0, 0.3, 1.65, 0.56, colour, "-y -z")
            m.box(R, -0.3, 1.12, 0.56, 0.3, 1.63, 0.61, shade(colour, 1.1), "-z")
            if ajar:
                m.quad(R, [(-0.26, 0.1, 0.565), (0.26, 0.1, 0.565), (0.26, 1.06, 0.565), (-0.26, 1.06, 0.565)], SOOT)
                m.sheet(R, [(-0.3, 0.08, 0.57), (-0.12, 0.08, 1.08), (-0.12, 1.08, 1.08), (-0.3, 1.08, 0.57)], shade(colour, 1.1))
                for t in (0.4, 0.72):
                    m.quad(R, [(-0.26, t, 0.57), (0.26, t, 0.57), (0.26, t + 0.03, 0.57), (-0.26, t + 0.03, 0.57)], STEEL)
            else:
                m.box(R, -0.3, 0.08, 0.56, 0.3, 1.08, 0.61, shade(colour, 1.1), "-z")
            self.m.box(R, 0.2, 1.2, 0.61, 0.24, 1.45, 0.64, DARK, "-z")

    def toilet(self, u, v, y, facing, mirror=True):
        """A toilet and a wash basin side by side, 1.1 wide, on one collider."""
        m = self.m
        with self.put(u, v, y, facing, 1.1, 0.6, 0.82):
            m.box(R, -0.5, 0.4, 0.0, -0.08, 0.8, 0.18, CHINA, "-z -y")
            m.drum(R, -0.29, 0.36, 0.0, 0.4, 0.13, CHINA, 6, False, 0.21)
            m.drum(R, -0.29, 0.36, 0.4, 0.41, 0.21, SOOT, 6)
            m.sheet(R, [(-0.47, 0.42, 0.19), (-0.11, 0.42, 0.19), (-0.13, 0.8, 0.24), (-0.45, 0.8, 0.24)], shade(CHINA, 0.9))
            m.drum(R, 0.27, 0.2, 0.0, 0.68, 0.07, CHINA, 4, False)
            m.box(R, 0.0, 0.66, 0.0, 0.54, 0.82, 0.44, CHINA, "-z +y")
            m.quad(R, [(0.0, 0.8, 0.44), (0.54, 0.8, 0.44), (0.54, 0.8, 0.0), (0.0, 0.8, 0.0)], shade(CHINA, 0.55))
            m.beam(R, (0.27, 0.8, 0.03), (0.27, 0.94, 0.16), 0.03, STEEL, 3)
            if mirror:
                m.box(R, 0.05, 1.2, 0.0, 0.5, 1.75, 0.03, STEEL, "-z")
                m.quad(R, [(0.08, 1.23, 0.035), (0.47, 1.23, 0.035), (0.47, 1.72, 0.035), (0.08, 1.72, 0.035)], tint(120, 138, 142))

    def bath(self, u, v, y, facing, w=1.6, grime=BARE):
        """An enamel bath with its long side to the wall."""
        m, p = self.m, w / 2
        with self.put(u, v, y, facing, w, 0.74, 0.56):
            m.box(R, -p, 0.0, 0.0, p, 0.52, 0.72, CHINA, "-y +y -z")
            for a0, b0, a1, b1 in ((-p, 0.0, p, 0.08), (-p, 0.64, p, 0.74), (-p, 0.08, -p + 0.1, 0.64), (p - 0.1, 0.08, p, 0.64)):
                m.box(R, a0, 0.52, b0, a1, 0.56, b1, shade(CHINA, 1.1), "-y -z" if a1 - a0 > 1 else "-y +z -z")
            m.quad(R, [(-p + 0.1, 0.3, 0.64), (p - 0.1, 0.3, 0.64), (p - 0.1, 0.3, 0.08), (-p + 0.1, 0.3, 0.08)], shade(grime, 0.7))
            m.quad(R, [(-p + 0.1, 0.3, 0.08), (p - 0.1, 0.3, 0.08), (p - 0.1, 0.52, 0.08), (-p + 0.1, 0.52, 0.08)], CHINA)
            m.quad(R, [(-p + 0.1, 0.3, 0.64), (-p + 0.1, 0.3, 0.08), (-p + 0.1, 0.52, 0.08), (-p + 0.1, 0.52, 0.64)], CHINA)
            m.beam(R, (p - 0.2, 0.56, 0.04), (p - 0.2, 0.8, 0.18), 0.04, STEEL, 3)

    def shower(self, u, v, y, facing):
        """A tray low enough to step on, its head and a torn curtain."""
        m = self.m
        with m.at(u, y, v, YAW[facing]):
            m.box(R, -0.45, 0.0, 0.0, 0.45, 0.045, 0.9, CHINA, "-y -z")
            m.beam(R, (0.0, 1.0, 0.03), (0.0, 2.1, 0.05), 0.03, STEEL, 3)
            m.drum(R, 0.0, 0.22, 2.02, 2.1, 0.09, STEEL, 6, False, 0.03)
            m.beam(R, (-0.45, 2.05, 0.88), (0.45, 2.05, 0.88), 0.025, STEEL, 3)
            for a, low in ((-0.42, 0.15), (-0.2, 0.3)):
                m.sheet(R, [(a, low, 0.84), (a + 0.2, low + 0.06, 0.92), (a + 0.2, 2.04, 0.9), (a, 2.04, 0.86)], tint(120, 150, 148))
        c, s = np.cos(YAW[facing]), np.sin(YAW[facing])
        self.mark(u + 0.45 * s, v + 0.45 * c, y, 0.45)

    # --- bedrooms and living rooms

    def cot(self, u, v, y, facing, w=0.95, colour=DENIM, frame=OAK, long=2.0):
        """A bed with its head at the wall, a slanted headboard, a hollow in the mattress, the blanket thrown back."""
        m, p = self.m, w / 2
        with self.put(u, v, y, facing, w, long, 0.55):
            m.quad(R, [(-p, 0.0, 0.1), (p, 0.0, 0.1), (p - 0.05, 1.02, 0.03), (-p + 0.05, 1.02, 0.03)], frame)
            m.quad(R, [(-p + 0.05, 1.02, 0.03), (p - 0.05, 1.02, 0.03), (p - 0.05, 1.02, 0.0), (-p + 0.05, 1.02, 0.0)], shade(frame, 1.3))
            m.box(R, -p, 0.18, 0.1, p, 0.34, long, frame, "-y -z +y")
            for a in (-p + 0.05, p - 0.05):
                m.post(R, a, long - 0.06, 0.0, 0.18, 0.08, frame)
            q = p - 0.03
            m.box(R, -q, 0.34, 0.1, q, 0.48, long - 0.03, LINEN, "-y -z +y")
            m.quad(R, [(-q, 0.45, 0.8), (q, 0.45, 0.8), (q, 0.5, 0.1), (-q, 0.5, 0.1)], LINEN)
            m.quad(R, [(-q, 0.49, long - 0.03), (q, 0.49, long - 0.03), (q, 0.45, 0.8), (-q, 0.45, 0.8)], LINEN)
            for a in ((-0.5, 0.5) if w > 1.2 else (0.0,)):
                with m.at(a * p, 0.47, 0.34, 0.15 + 0.1 * a):
                    m.box(R, -0.27, 0, -0.17, 0.27, 0.11, 0.17, shade(LINEN, 1.25), "-y")
            m.quad(R, [(-q - 0.03, 0.52, long), (q + 0.03, 0.52, long), (q + 0.03, 0.55, 1.15), (-q - 0.03, 0.54, 0.75)], colour)
            m.quad(R, [(-q - 0.03, 0.2, long + 0.01), (q + 0.03, 0.28, long + 0.01), (q + 0.03, 0.52, long + 0.01), (-q - 0.03, 0.52, long + 0.01)], shade(colour, 0.8))
            m.quad(R, [(q + 0.03, 0.16, long), (q + 0.03, 0.24, 1.15), (q + 0.03, 0.55, 1.15), (q + 0.03, 0.52, long)], shade(colour, 0.8))
            m.quad(R, [(-q - 0.03, 0.22, 0.75), (-q - 0.03, 0.12, long), (-q - 0.03, 0.52, long), (-q - 0.03, 0.54, 0.75)], shade(colour, 0.8))

    def wardrobe(self, u, v, y, facing, w=1.1, colour=OAK, h=1.95, ajar=True):
        """Two doors, one hanging open on what was left behind."""
        m, p = self.m, w / 2
        with self.put(u, v, y, facing, w, 0.55, h):
            m.box(R, -p, 0.0, 0.0, p, h, 0.52, colour, "-y -z +z")
            m.box(R, -p - 0.03, h, 0.0, p + 0.03, h + 0.06, 0.57, shade(colour, 1.2), "-z")
            m.box(R, 0.01, 0.08, 0.5, p - 0.02, h - 0.04, 0.54, shade(colour, 1.15), "-z")
            m.box(R, 0.1, 0.25, 0.54, p - 0.1, h - 0.25, 0.55, shade(colour, 0.85), "-z")
            m.quad(R, [(-p, 0.0, 0.52), (p, 0.0, 0.52), (p, 0.08, 0.52), (-p, 0.08, 0.52)], shade(colour, 0.7))
            if ajar:
                m.quad(R, [(-p + 0.03, 0.08, 0.3), (0.0, 0.08, 0.3), (0.0, h, 0.3), (-p + 0.03, h, 0.3)], SOOT)
                m.sheet(R, [(-p, 0.08, 0.53), (-p - 0.08, 0.08, 0.53 + p * 0.9), (-p - 0.08, h - 0.04, 0.53 + p * 0.9), (-p, h - 0.04, 0.53)][::-1], shade(colour, 1.15))
                for k, c in enumerate((PLUM, DENIM, MUSTARD)[: 2 if w < 1 else 3]):
                    a = -p + 0.1 + k * 0.13
                    m.quad(R, [(a, 0.7 - 0.12 * k, 0.36), (a + 0.12, 0.72, 0.42), (a + 0.12, h - 0.25, 0.42), (a, h - 0.25, 0.36)], c)
                m.box(R, -p + 0.06, 0.08, 0.32, -0.08, 0.2, 0.5, CARD, "-y -z")
            else:
                m.box(R, -p + 0.02, 0.08, 0.5, -0.01, h - 0.04, 0.54, shade(colour, 1.15), "-z")

    def drawers(self, u, v, y, facing, w=0.9, h=0.85, colour=PINE):
        """A chest with one drawer pulled out."""
        m, p = self.m, w / 2
        with self.put(u, v, y, facing, w, 0.48, h):
            m.box(R, -p, 0.0, 0.0, p, h, 0.42, colour, "-y -z")
            m.box(R, -p - 0.02, h, 0.0, p + 0.02, h + 0.03, 0.46, shade(colour, 1.2), "-z -y")
            for k in range(3):
                t, out = 0.06 + k * h / 3.2, 0.6 if k == 1 else 0.45
                m.box(R, -p + 0.04, t, 0.42, p - 0.04, t + h / 3.6, out, shade(colour, 0.85), "-z -y")
        with self.m.at(u, y + h + 0.03, v, YAW[facing]):
            self.m.box(R, -p + 0.1, 0, 0.1, -p + 0.3, 0.26, 0.13, OAK, "-y")
            self.bottle(0.1, 0.2, 0, PLUM, 0.18)
            self.book(p - 0.2, 0.22, 0, 0.4, GREEN)

    def telly(self, u, v, y, facing, broken=True):
        """An old set on a low stand."""
        m = self.m
        with self.put(u, v, y, facing, 1.1, 0.46, 1.0):
            m.box(R, -0.55, 0.36, 0.0, 0.55, 0.42, 0.45, OAK)
            m.box(R, -0.55, 0.05, 0.0, 0.55, 0.1, 0.45, OAK, "-y")
            for a in (-0.53, 0.53):
                m.box(R, a - 0.02, 0.0, 0.02, a + 0.02, 0.36, 0.44, shade(OAK, 0.8), "-y +y")
            m.box(R, -0.34, 0.42, 0.12, 0.34, 0.98, 0.44, SOOT, "-y")
            m.box(R, -0.22, 0.48, 0.0, 0.22, 0.9, 0.12, DARK, "-y +z")
            m.quad(R, [(-0.29, 0.48, 0.445), (0.17, 0.48, 0.445), (0.17, 0.92, 0.445), (-0.29, 0.92, 0.445)], tint(96, 116, 118))
            if broken:
                m.quad(R, [(-0.16, 0.6, 0.45), (0.08, 0.55, 0.45), (0.02, 0.8, 0.45), (-0.1, 0.78, 0.45)], DARK)
            self.book(-0.3, 0.22, 0.1, 0.1, BLUE)
            self.book(0.2, 0.2, 0.1, 0.5, RED)

    def stock(self, u, v, y, facing, w=2.0, h=1.9, d=0.42, colour=OAK, goods="goods"):
        """Wall shelving with real shelves, the picture of what is left behind them."""
        m, p = self.m, w / 2
        with self.put(u, v, y, facing, w, d, h):
            m.box(R, -p, 0.0, 0.0, p, h, 0.06, colour, "-y -z +z")
            n = max(1, int(round(w / 1.6)))
            for k in range(n):
                m.picture(goods, -p + (k + 0.5) * w / n, h / 2, 0.07, w / n, h - 0.06, colour=LIT)
            for t in (0.12, h / 3 + 0.04, 2 * h / 3 + 0.02, h - 0.03):
                m.box(R, -p, t - 0.03, 0.0, p, t, d, shade(colour, 1.1), "-z")
            for a in (-p, p - 0.04):
                m.box(R, a, 0.0, 0.0, a + 0.04, h, d, colour, "-y -z")

    def heap(self, u, v, y, w=1.1, d=1.0, h=1.0, colour=CARD, seed=0):
        """Cartons piled on a pallet."""
        m, rng = self.m, np.random.default_rng(seed)
        self.stop(u - w / 2, u + w / 2, v - d / 2, v + d / 2, y, y + h)
        for a in (-0.4, 0.0, 0.4):
            m.box(R, u + a * w - 0.05, y, v - d / 2, u + a * w + 0.05, y + 0.1, v + d / 2, shade(PINE, 0.6), "-y +y")
        m.box(R, u - w / 2, y + 0.1, v - d / 2, u + w / 2, y + 0.14, v + d / 2, shade(PINE, 0.8))
        for k, (a, b) in enumerate(((-0.25, -0.25), (0.25, -0.22), (-0.24, 0.25), (0.25, 0.25), (-0.1, -0.1))):
            t = y + 0.14 if k < 4 else y + 0.14 + 0.36
            s, tall = 0.24 * min(w, d), rng.uniform(0.36, 0.46) if k < 4 else h - 0.52
            with m.at(u + a * w, t, v + b * d, rng.uniform(-0.12, 0.12)):
                m.box(R, -s, 0, -s, s, tall, s, shade(colour, rng.uniform(0.75, 1.15)), "-y")
                m.quad(R, [(-0.04, tall + 0.004, s), (0.04, tall + 0.004, s), (0.04, tall + 0.004, -s), (-0.04, tall + 0.004, -s)], SAND)

    def desk(self, u, v, y, w=1.3, d=0.7, colour=OAK, cloth=None, seed=0):
        """A dining table with four legs, a meal left on it."""
        m, p, q = self.m, w / 2, d / 2
        self.stop(u - p, u + p, v - q, v + q, y, y + 0.76)
        m.box(R, u - p, y + 0.71, v - q, u + p, y + 0.76, v + q, colour)
        for a in (-1, 1):
            for b in (-1, 1):
                m.post(R, u + a * (p - 0.07), v + b * (q - 0.07), y, y + 0.71, 0.07, shade(colour, 0.7))
        if cloth:
            self.cloth(u, v, y + 0.765, w * 0.8, d + 0.02, cloth)
        self.laid(u, v, y + 0.77, 2, seed)

    def basin(self, u, v, y, facing):
        """A wash stand: a cupboard, a bowl and a jug, a mirror over it."""
        m = self.m
        with self.put(u, v, y, facing, 0.8, 0.48, 0.85):
            m.box(R, -0.4, 0.0, 0.0, 0.4, 0.82, 0.44, SAGE, "-y -z")
            m.box(R, -0.42, 0.82, 0.0, 0.42, 0.85, 0.48, BARE, "-z")
            m.box(R, -0.34, 0.12, 0.44, -0.02, 0.72, 0.46, shade(SAGE, 1.25), "-z")
            m.quad(R, [(0.03, 0.12, 0.445), (0.34, 0.12, 0.445), (0.34, 0.72, 0.445), (0.03, 0.72, 0.445)], SOOT)
            m.drum(R, 0.08, 0.24, 0.85, 0.97, 0.1, CHINA, 6, False, 0.18)
            m.drum(R, 0.08, 0.24, 0.92, 0.93, 0.16, tint(92, 108, 108), 6)
            m.drum(R, -0.25, 0.22, 0.85, 1.12, 0.08, CHINA, 6, True, 0.05)
            m.box(R, -0.25, 1.3, 0.0, 0.25, 1.85, 0.03, OAK, "-z")
            m.quad(R, [(-0.21, 1.34, 0.035), (0.21, 1.34, 0.035), (0.21, 1.81, 0.035), (-0.21, 1.81, 0.035)], tint(120, 138, 142))

    def coats(self, u, v, y, facing, n=3):
        m = self.m
        with m.at(u, y, v, YAW[facing]):
            m.box(R, -0.5, 1.62, 0.0, 0.5, 1.72, 0.03, OAK, "-z")
            for k in range(n):
                a, c = -0.36 + 0.36 * k, (DENIM, OCHRE, SAGE)[k % 3]
                m.quad(R, [(a - 0.17, 0.75 + 0.1 * (k % 2), 0.13), (a + 0.17, 0.7, 0.13), (a + 0.09, 1.62, 0.05), (a - 0.09, 1.62, 0.05)], c)
            for a in (-0.3, -0.16, 0.2):
                m.box(R, a - 0.05, 0.0, 0.08, a + 0.05, 0.09, 0.34, SOOT, "-y")


# --- the kit houses' own colliders --------------------------------------------------------------

@lru_cache
def before():
    kept = EXPORT / "before_rework"
    return read_csv(kept / "map_instances.csv")[1:], np.array(read_csv(kept / "map_solids.csv")[1:], float)


def shell_of(kind, hu, hv):
    """The colliders most houses of `kind` have, in their own frame; `hu` by `hv` is half their plot."""
    rows, solids = before()
    seen = Counter()
    for r in rows:
        if r[1] != kind:
            continue
        x, y, z, yaw = map(float, r[2:6])
        near = solids[np.hypot(solids[:, 0] - x, solids[:, 1] - z) < np.hypot(hu, hv)]
        u, v = to_local(x, z, yaw, near[:, 0], near[:, 1])
        turn = (near[:, 4] + yaw) % np.pi
        across = np.abs(turn - np.pi / 2) < 0.01
        square = across | (np.minimum(turn, np.pi - turn) < 0.01)
        a, b = np.where(across, near[:, 3], near[:, 2]), np.where(across, near[:, 2], near[:, 3])
        mine = square & (np.abs(u) + a < hu) & (np.abs(v) + b < hv) & (near[:, 5] > y - 6)
        box = np.c_[u - a, u + a, v - b, v + b, near[:, 5] - y, near[:, 5] - y + near[:, 6]][mine]
        seen[tuple(sorted(map(tuple, (box.round(2) + 0.0).tolist())))] += 1
    assert seen, f"no {kind} on the map as it was"
    return list(seen.most_common(1)[0][0])


def area(node, f, host, shell, spaces, starts, looks=""):
    return Area(node, f.m, f.solid, host=host, spaces=spaces, shell=shell, starts=starts, marks=f.marks, built=f.built, looks=looks)


# --- the six houses: what they have stays, `y` is their boards ----------------------------------

Y = 0.10
IN = 4.8    # half the inside length of the small houses


def cabin_a():
    """One room for a couple who were packing."""
    f = Home()
    f.boards(-5, 5, -2.5, 2.7, Y, OAK)
    f.kitchen(0.38, 2.28, Y, "-z", 2.2, SAGE, False, 0)
    f.cot(-4.28, -2.28, Y, "+z", 0.95, DENIM)
    f.suitcase(-4.25, -1.0, Y + 0.54, 0.35)
    f.drawers(-4.78, 0.55, Y, "+x", 0.85)
    f.cloth(-1.5, -0.9, Y + 0.5, 0.6, 0.98, MUSTARD, 0.14)
    f.book(-1.6, -0.7, Y + 0.505, 0.5, BLUE)
    f.bottle(-1.3, -1.1, Y + 0.505, GREEN)
    f.cloth(3.2, 0.3, Y + 1.025, 1.2, 1.0, LINEN)
    f.laid(3.2, 0.3, Y + 1.03, 2, 1)
    f.rug(-1.5, 0.0, Y, 2.2, 1.3, PLUM)
    f.nailed(4.96, 0.0, Y, "-x", 2.7, 1.8, 4, 1)
    f.curtain(-4.96, -1.5, Y, "+x", 0.5, 1.95, OCHRE)
    f.curtain(-4.96, 1.5, Y, "+x", 0.4, 1.95, OCHRE)
    f.frame(-1.5, -2.48, Y + 1.55, "+z", 0.8, 0.5, SAGE, 0.03)
    f.coats(-2.7, 2.48, Y, "-z")
    f.lamp(3.2, 0.3, Y + 2.45)
    f.carton(-3.0, -1.85, Y, 0.3)
    f.fallen(1.4, -0.5, Y, 0.7)
    f.litter(0.4, 0.9, Y, "papers", 1.6, 1.2)
    return f, [Space("one_room", -4.8, 4.8, -2.3, 2.3, Y)]


def cabin_b():
    """A flat-roofed place whose sofa parts the bed from the table."""
    f = Home()
    f.boards(-5, 5, -2.5, 2.7, Y, PINE)
    f.kitchen(1.2, 2.28, Y, "-z", 2.4, BRICK, False, 1)
    f.fridge(-0.45, 2.28, Y, "-z")
    f.mesh("sofa", 1.4, Y, 0.0, YAW["-x"])
    f.telly(-4.78, -1.6, Y, "+x")
    f.bedding(2.95, 4.8, -1.2, 0.4, Y + 0.45, "+x", PLUM)
    f.cloth(-2.0, 0.4, Y + 1.025, 1.3, 1.0, SAGE)
    f.laid(-2.0, 0.4, Y + 1.03, 2, 2)
    f.rug(0.1, -0.2, Y, 1.5, 1.9, BRICK)
    f.tin(0.4, -2.1, Y + 1.0, RED)
    f.bottle(0.7, -2.05, Y + 1.0, OCHRE)
    f.nailed(-2.5, -2.46, Y, "+z", 2.7, 1.8, 5, 2)
    f.curtain(4.96, -1.5, Y, "-x", 0.5, 1.95, SAGE)
    f.curtain(4.96, 1.5, Y, "-x", 0.5, 1.95, SAGE)
    f.frame(0.6, -2.48, Y + 1.6, "+z", 0.7, 0.5, BRICK, 0.04)
    f.lamp(-2.0, 0.4, Y + 2.4, RED)
    f.carton(3.4, -1.85, Y, 0.2)
    f.carton(4.1, -1.9, Y, 0.7, 0.4, False)
    f.litter(2.5, 1.2, Y, "blood", 0.9, 1.0)
    f.m.picture("hand", 2.7, Y + 1.2, 2.48, 0.22, 0.3, "-z")
    return f, [Space("one_room", -4.8, 4.8, -2.3, 2.3, Y)]


def longhouse():
    """R2_F: kitchen and living room in a row, a bedroom behind a wall."""
    f = Home()
    f.boards(-7.5, 7.5, -2.5, 2.7, Y, OAK)
    f.wall((3.56, -2.3), (3.56, 2.3), Y, [(0.0, 1.1)], CREAM, 2.55)
    f.kitchen(-1.4, 2.28, Y, "-z", 2.4, CREAM, False, 1)
    f.fridge(0.25, 2.28, Y, "-z", SAGE)
    f.telly(-4.0, 2.28, Y, "-z", False)
    f.wardrobe(6.65, 2.28, Y, "-z", 1.1, OAK)
    f.drawers(4.5, -2.28, Y, "+z", 1.0)
    f.bedding(5.45, 7.3, -1.1, 0.5, Y + 0.45, "+x", SAGE)
    f.cloth(-5.8, -1.2, Y + 1.025, 1.4, 0.98, BRICK)
    f.laid(-5.8, -1.2, Y + 1.03, 2, 0)
    f.cloth(-2.5, -0.8, Y + 0.5, 0.5, 0.98, LINEN, 0.12)
    f.tin(-2.5, -0.7, Y + 0.505, MUSTARD)
    f.mesh("armchair", 1.9, Y, -0.55, YAW["-x"] + 0.25, tone=(0.8, 1.0, 0.9))
    f.rug(-0.4, 0.0, Y, 2.0, 1.5, DENIM)
    f.rug(4.6, 1.2, Y, 1.3, 1.0, PLUM, 0.2)
    f.nailed(7.46, 0.0, Y + 0.15, "-x", 2.8, 1.8, 4, 4)
    f.curtain(-6.4, -2.46, Y, "+z", 0.4, 1.95, MUSTARD)
    f.curtain(-3.6, -2.46, Y, "+z", 0.4, 1.95, MUSTARD)
    f.frame(3.48, -1.2, Y + 1.5, "-x", 0.8, 0.55, DENIM, 0.05)
    f.frame(3.64, -1.0, Y + 1.5, "+x", 0.5, 0.6, PLUM)
    f.lamp(-0.4, 0.0, Y + 2.5)
    f.lamp(5.0, 0.6, Y + 2.5, SAGE)
    f.suitcase(4.7, 0.75, Y, -0.5, DENIM)
    f.fallen(-4.2, 0.6, Y, 1.0)
    f.litter(2.7, 0.8, Y, "papers", 1.2, 1.0)
    f.litter(4.4, 0.3, Y, "blood", 1.0, 1.0)
    return f, [Space("living_kitchen", -7.3, 3.5, -2.3, 2.3, Y), Space("bedroom", 3.62, 7.3, -2.3, 2.3, Y)]


def gable_house():
    """R2_C: bedroom and bathroom at the back, one large room in front."""
    f = Home()
    f.boards(-5, 5, -5, 5.2, Y, PINE, 12)
    f.wall((-IN, -1.9), (IN, -1.9), Y, [(-0.95, 0.2), (2.3, 3.4)], CREAM, 2.55)
    f.wall((1.5, -IN), (1.5, -1.96), Y, (), CREAM, 2.55)
    f.wardrobe(-1.5, -IN, Y, "+z", 1.2)
    f.bath(IN - 0.02, -3.3, Y, "-x", 1.7)
    f.toilet(3.1, -IN, Y, "+z", False)
    f.kitchen(IN - 0.02, -0.35, Y, "-x", 2.4, SAGE, False, 0)
    f.fridge(IN - 0.02, 1.25, Y, "-x")
    f.telly(1.8, 0.55, Y, "+z")
    f.mesh("armchair", -1.1, Y, 2.5, 2.3, tone=(0.8, 0.9, 1.1))
    f.bedding(-4.8, -2.95, -3.8, -2.2, Y + 0.45, "-x", DENIM)
    f.cloth(-3.0, -0.5, Y + 1.025, 1.4, 0.98, LINEN)
    f.laid(-3.0, -0.5, Y + 1.03, 2, 1)
    f.cloth(1.8, 3.0, Y + 0.5, 1.0, 0.98, MUSTARD, 0.12)
    f.book(1.5, 3.1, Y + 0.505)
    f.bottle(2.2, 2.9, Y + 0.505, OCHRE)
    f.rug(1.8, 1.9, Y, 2.4, 1.5, PLUM)
    f.rug(-1.2, -2.9, Y, 1.8, 1.0, SAGE)
    f.coats(-2.7, 4.98, Y, "-z")
    f.nailed(-4.96, 2.5, Y + 0.15, "+x", 2.8, 1.8, 5, 6)
    f.curtain(4.96, 1.0 + 3.0, Y, "-x", 0.4, 1.95, OCHRE)
    f.frame(-3.0, -1.82, Y + 1.5, "+z", 0.9, 0.55, SAGE, 0.04)
    f.frame(-3.4, -4.98, Y + 1.6, "+z", 0.6, 0.45, BRICK)
    f.lamp(-3.0, -0.5, Y + 2.5)
    f.lamp(1.8, 2.2, Y + 2.5, SAGE)
    f.suitcase(-1.5, -2.65, Y, 0.4)
    f.carton(-3.3, 1.9, Y, 0.4, 0.5)
    f.carton(-2.7, 1.6, Y, 1.0, 0.4, False)
    f.fallen(0.0, 1.2, Y, 2.0)
    f.litter(2.9, -2.9, Y, "blood", 1.1, 1.2)
    f.litter(-1.9, 3.6, Y, "papers", 1.6, 1.2)
    return f, [Space("bedroom", -IN, 1.44, -IN, -1.96, Y), Space("bathroom", 1.56, IN, -IN, -1.96, Y), Space("living_kitchen", -IN, IN, -1.84, IN, Y)]


def steep_house():
    """R2_D: the children's room and a bathroom on the right, the kitchen at the back."""
    f = Home()
    f.boards(-5, 5, -5, 5.2, Y, OAK, 12)
    f.wall((0.7, -IN), (0.7, -0.96), Y, [(-2.3, -1.2)], tint(150, 164, 158), 2.6)
    f.wall((0.64, -0.9), (IN, -0.9), Y, (), tint(150, 164, 158), 2.6)
    f.wall((2.6, -0.84), (2.6, 1.45), Y, [(0.0, 1.1)], CREAM, 2.6)
    f.wall((2.66, 1.45), (IN, 1.45), Y, (), CREAM, 2.6)
    f.kitchen(0.62, -3.85, Y, "-x", 1.8, CREAM, True, 0)
    f.fridge(-4.4, -IN, Y, "+z", CHINA, False)
    f.wardrobe(0.78, -3.5, Y, "+x", 1.1, tint(140, 150, 160))
    f.bath(4.0, -0.83, Y, "+z", 1.55)
    f.toilet(4.2, 1.38, Y, "-z")
    f.telly(-IN, 2.65, Y, "+x")
    f.bedding(2.95, 4.8, -3.5, -2.5, Y + 0.45, "+x", BLUE)
    f.bedding(2.95, 4.8, -2.3, -1.3, Y + 0.45, "+x", MUSTARD)
    f.mesh("bear", 3.6, Y + 0.5, -1.8, -1.2, stop=False)
    f.marks.pop()    # it lies on the bed
    f.cloth(-3.2, 0.2, Y + 1.025, 0.98, 1.3, SAGE)
    f.laid(-3.2, 0.2, Y + 1.03, 2, 2)
    f.cloth(2.0, 3.0, Y + 0.5, 0.6, 0.98, BRICK, 0.12)
    f.book(2.0, 3.1, Y + 0.505)
    f.rug(1.2, 2.0, Y, 2.0, 1.4, BRICK)
    f.rug(1.9, -2.6, Y, 1.2, 1.7, MUSTARD, 0.15)
    for k, c in enumerate((RED, BLUE, MUSTARD, GREEN, RED)):    # building bricks
        with f.m.at(1.6 + 0.22 * k, Y + 0.02, -2.9 + 0.23 * (k * 3 % 4), k * 0.7):
            f.m.box(R, -0.06, 0, -0.06, 0.06, 0.12, 0.06, c, "-y")
    f.coats(-2.7, 4.98, Y, "-z")
    f.nailed(-4.96, -2.5, Y, "+x", 2.8, 1.8, 4, 8)
    f.curtain(4.96, -1.05, Y, "-x", 0.4, 1.95, BLUE)
    f.frame(1.8, -0.98, Y + 1.5, "-z", 0.7, 0.5, MUSTARD, 0.03)
    f.frame(2.52, -0.45, Y + 1.5, "-x", 0.5, 0.65, SAGE)
    f.lamp(-3.2, 0.2, Y + 2.5, SAGE)
    f.lamp(2.0, -2.4, Y + 2.5, MUSTARD)
    f.fallen(-1.7, -2.0, Y, 2.4)
    f.carton(-1.9, 2.6, Y, 0.4, 0.5)
    f.litter(-1.2, -2.6, Y, "papers", 1.8, 1.3)
    f.litter(1.6, 0.4, Y, "blood", 1.1, 1.3)
    return f, [Space("kitchen_living", -IN, 0.64, -IN, IN, Y), Space("living", 0.64, IN, 1.51, IN, Y), Space("hall", 0.64, 2.54, -0.84, 1.51, Y),
               Space("bedroom", 0.76, IN, -IN, -0.96, Y), Space("bathroom", 2.66, IN, -0.84, 1.39, Y)]


def big_house():
    """R2_E: the largest, its rooms along the back wall; someone camped by the front windows."""
    f = Home()
    f.boards(-7.5, 7.5, -5, 5.2, Y, OAK, 12)
    f.wall((0.8, -1.5), (7.3, -1.5), Y, [(1.3, 2.4), (3.6, 4.7)], CREAM, 2.45)
    f.wall((0.8, -IN), (0.8, -1.56), Y, (), CREAM, 2.45)
    f.wall((3.0, -IN), (3.0, -1.56), Y, (), CREAM, 2.45)
    f.bath(2.93, -3.35, Y, "-x", 1.6)
    f.toilet(0.87, -3.6, Y, "+x")
    f.kitchen(0.73, -3.0, Y, "-x", 2.4, SAGE, True, 1)
    f.fridge(-3.7, -IN, Y, "+z")
    f.wardrobe(3.07, -3.0, Y, "+x", 1.2)
    f.cot(-3.4, 2.0, Y, "+z", 0.9, SAGE, tint(92, 100, 84), 1.9)    # the camp bed
    u, v = 3.9, 0.55    # a table tennis table, one side of its net torn down
    f.stop(u - 1.25, u + 1.25, v - 0.7, v + 0.7, Y, Y + 0.76)
    f.m.box(R, u - 1.25, Y + 0.72, v - 0.7, u + 1.25, Y + 0.76, v + 0.7, tint(56, 96, 82))
    for b in (-0.69, -0.015, 0.66):
        f.m.quad(R, [(u - 1.25, Y + 0.765, v + b + 0.03), (u + 1.25, Y + 0.765, v + b + 0.03), (u + 1.25, Y + 0.765, v + b), (u - 1.25, Y + 0.765, v + b)], WHITE)
    f.m.sheet(R, [(u, Y + 0.76, v + 0.78), (u, Y + 0.76, v - 0.5), (u, Y + 0.78, v - 0.5), (u, Y + 0.92, v + 0.78)], LINEN)
    for a in (-0.9, 0.9):
        f.m.box(R, u + a - 0.04, Y, v - 0.55, u + a + 0.04, Y + 0.72, v + 0.55, DARK, "-y +y")
    f.m.drum(R, u - 0.7, v + 0.2, Y + 0.765, Y + 0.785, 0.09, RED, 6)
    f.tin(u + 0.6, v - 0.3, Y + 0.765, STEEL)
    f.bottle(u + 0.8, v + 0.25, Y + 0.765, GREEN)
    f.bedding(-7.3, -5.45, -3.5, -2.5, Y + 0.45, "-x", PLUM)
    f.bedding(5.45, 7.3, -3.8, -2.2, Y + 0.45, "+x", DENIM)
    f.cloth(-4.5, 0.0, Y + 1.025, 1.4, 0.98, MUSTARD)
    f.laid(-4.5, 0.0, Y + 1.03, 2, 0)
    f.cloth(2.5, 3.0, Y + 0.5, 1.0, 0.98, SAGE, 0.12)
    f.book(2.3, 3.0, Y + 0.505)
    f.rug(-6.0, -1.9, Y, 1.7, 1.0, SAGE)
    f.rug(2.4, 2.3, Y, 2.4, 1.2, PLUM)
    f.rug(-0.9, 1.0, Y, 1.4, 1.0, BRICK, 0.3)
    f.tin(-2.55, 2.5, Y, SOOT, 0.16, 0.3)    # a fire in a bucket
    f.mark(-2.55, 2.5, Y)
    f.nailed(0.0, 4.96, Y + 0.2, "-z", 2.8, 1.8, 5, 10)
    f.nailed(-3.75, 4.96, Y, "-z", 1.8, 1.8, 4, 11)
    f.curtain(-7.46, 1.0, Y, "+x", 0.4, 2.05, OCHRE)
    f.curtain(-7.46, 4.0, Y, "+x", 0.4, 2.05, OCHRE)
    f.coats(-5.2, 4.98, Y, "-z", 2)
    f.frame(5.8, -1.42, Y + 1.5, "+z", 0.9, 0.55, DENIM, 0.05)
    f.lamp(-4.5, 0.0, Y + 2.4)
    f.lamp(3.9, 0.55, Y + 2.4, SAGE)
    f.suitcase(-2.2, 3.3, Y, 0.9)
    f.carton(-5.6, 2.4, Y, 0.4, 0.5)
    f.fallen(-1.9, -1.9, Y, 0.6)
    f.litter(3.5, -2.8, Y, "blood", 0.8, 1.2)
    f.litter(-0.9, -0.9, Y, "papers", 1.7, 1.3)
    return f, [Space("living_kitchen", -7.3, 0.74, -IN, IN, Y), Space("living", 0.74, 7.3, -1.44, IN, Y), Space("bathroom", 0.86, 2.94, -IN, -1.56, Y),
               Space("bedroom", 3.06, 7.3, -IN, -1.56, Y)]


# --- shops --------------------------------------------------------------------------------------

def till(f, u, v, y, w=1.9, colour=OAK, cafe=False):
    """The counter, its front toward +v, the till forced open."""
    m = f.m
    with f.put(u, v, y, "+z", w, 0.6, 0.98):
        m.box(R, -w / 2, 0.0, 0.03, w / 2, 0.94, 0.55, colour, "-y +y")
        m.box(R, -w / 2, 0.94, 0.0, w / 2, 0.98, 0.6, BARE)
        for k in range(3):
            a = -w / 2 + (k + 0.5) * w / 3
            m.box(R, a - w / 6 + 0.05, 0.12, 0.55, a + w / 6 - 0.05, 0.84, 0.57, shade(colour, 1.25), "-z -y")
        a = w / 2 - 0.4
        m.box(R, a - 0.22, 0.98, 0.1, a + 0.22, 1.12, 0.48, SOOT, "-y")
        m.box(R, a - 0.2, 1.0, -0.12, a + 0.2, 1.07, 0.1, STEEL)
        m.quad(R, [(a + 0.2, 1.12, 0.14), (a - 0.2, 1.12, 0.14), (a - 0.2, 1.3, 0.4), (a + 0.2, 1.3, 0.4)], CREAM)
        m.quad(R, [(a - 0.2, 1.12, 0.44), (a + 0.2, 1.12, 0.44), (a + 0.2, 1.3, 0.4), (a - 0.2, 1.3, 0.4)], SOOT)
        if cafe:
            for k in range(3):
                f.plate(-w / 2 + 0.25, 0.3, 0.98 + 0.03 * k)
            m.drum(R, -w / 2 + 0.6, 0.3, 0.98, 1.1, 0.12, PINE, 6, True, 0.09)
        else:
            f.tin(-w / 2 + 0.3, 0.35, 0.98, RED, 0.08, 0.18)
            f.book(-w / 2 + 0.65, 0.3, 0.98)


def brewer(f, u, v, y):
    """The coffee machine on the counter."""
    m = f.m
    m.box(R, u - 0.24, y, v - 0.16, u + 0.24, y + 0.42, v + 0.06, STEEL, "-y")
    m.box(R, u - 0.24, y + 0.3, v + 0.06, u + 0.24, y + 0.42, v + 0.2, BRICK, "-z")
    for a in (-0.1, 0.1):
        m.beam(R, (u + a, y + 0.24, v + 0.08), (u + a, y + 0.24, v + 0.3), 0.04, SOOT, 3)


def gondola(f, u, v, y, long, trade, h=1.4):
    """Double shelving along v, 0.9 deep, open to both sides."""
    m, p = f.m, long / 2
    f.stop(u - 0.45, u + 0.45, v - p, v + p, y, y + h)
    skin = STEEL if trade == "grocer" else PINE
    for s, face in ((1, "+x"), (-1, "-x")):
        m.picture("goods", u + s * 0.12, y + h / 2 + 0.03, v, long, h - 0.1, face, LIT)
    m.box(R, u - 0.1, y, v - p, u + 0.1, y + h, v + p, shade(skin, 0.7), "-y +x -x")
    for t, d in ((0.16, 0.45), (0.62, 0.38), (1.06, 0.32)):
        m.box(R, u - d, y + t - 0.04, v - p, u + d, y + t, v + p, skin, "-y" if t < 0.2 else "")
    rng = np.random.default_rng(int(long * 10 + u * 7 + 50))
    for k in range(5):    # what nobody wanted
        s, t = 1 - 2 * (k % 2), (0.16, 0.62, 0.62, 1.06, 0.16)[k]
        q = v + rng.uniform(-p + 0.2, p - 0.2)
        if trade == "grocer":
            f.tin(u + s * 0.26, q, y + t, (RED, MUSTARD, GREEN)[k % 3], 0.07, 0.16)
        else:
            m.box(R, u + s * 0.16, y + t, q - 0.12, u + s * 0.32, y + t + 0.18, q + 0.12, (RED, SAGE, MUSTARD)[k % 3], "-y")


def display(f, u, v, y, w, trade):
    """What stands in the window, on a low stage; its front toward -v, into the shop."""
    m, d = f.m, 0.5
    with f.put(u, v, y, "-z", w, d, 0.45):
        m.box(R, -w / 2, 0.0, 0.0, w / 2, 0.42, d, OAK, "-y")
        for k in range(int(w / 0.55)):
            a = -w / 2 + 0.3 + 0.55 * k
            if trade == "grocer":    # sloped crates, two of them empty
                m.box(R, a - 0.24, 0.42, 0.04, a + 0.24, 0.6, 0.46, PINE, "-y +y")
                m.quad(R, [(a - 0.22, 0.52, 0.44), (a + 0.22, 0.52, 0.44), (a + 0.22, 0.58, 0.06), (a - 0.22, 0.58, 0.06)], (BRICK, SOOT, SAGE, MUSTARD)[k % 4])
                if k % 4 != 1:
                    for b in (-0.1, 0.08):
                        m.drum(R, a + b, 0.25 + b, 0.55, 0.66, 0.07, (RED, SOOT, GREEN, OCHRE)[k % 4], 6, True, 0.03)
            elif trade == "hardware":    # paint
                f.tin(a - 0.08, 0.2, 0.42, STEEL, 0.1, 0.24)
                f.tin(a + 0.14, 0.32, 0.42, (RED, BLUE, CREAM)[k % 3], 0.1, 0.24)
                if k % 2:
                    f.tin(a, 0.22, 0.66, (MUSTARD, SAGE)[k // 2 % 2], 0.1, 0.24)
            else:
                f.plate(a, 0.25, 0.42, CHINA, (BRICK, OCHRE)[k % 2])


def tools_wall(f, u, v, y, facing, w=2.2):
    """A peg board: tools, and the pale outlines of those that are gone."""
    m = f.m
    with m.at(u, y, v, YAW[facing]):
        m.box(R, -w / 2, 0.75, 0.0, w / 2, 1.85, 0.03, tint(150, 128, 92), "-z")
        for k in range(int(w / 0.28)):
            a, c = -w / 2 + 0.2 + 0.28 * k, SOOT if k % 3 == 1 else (RED, STEEL, OCHRE)[k % 3]
            m.quad(R, [(a - 0.02, 0.95, 0.045), (a + 0.02, 0.95, 0.045), (a + 0.02, 1.5, 0.045), (a - 0.02, 1.5, 0.045)], c if k % 3 == 1 else PINE)
            m.quad(R, [(a - 0.09, 1.45, 0.05), (a + 0.09, 1.48, 0.05), (a + 0.09, 1.6, 0.05), (a - 0.09, 1.62, 0.05)], c)


def seat(f, u, v, y, k, yaw=0.0):
    """A cafe table for two."""
    m = f.m
    f.stop(u - 0.36, u + 0.36, v - 0.36, v + 0.36, y, y + 0.75)
    m.drum(R, u, v, y, y + 0.04, 0.24, SOOT, 4)
    m.post(R, u, v, y + 0.04, y + 0.71, 0.07, SOOT)
    m.drum(R, u, v, y + 0.71, y + 0.75, 0.4, (OAK, BRICK, DENIM)[k % 3], 8)
    f.plate(u - 0.15, v + 0.1, y + 0.75, CHINA, OCHRE if k % 2 else None)
    f.tin(u + 0.15, v - 0.08, y + 0.75, CHINA, 0.045, 0.09)
    if k % 3 == 2:
        f.fallen(u + 0.1, v + 0.72, y, 0.4)
    else:
        f.chair(u, v + 0.62, y, np.pi + yaw, colour=OAK)
    f.chair(u + 0.08, v - 0.64, y, yaw + 0.2, colour=OAK)


SHOPFRONT = {"grocer": SAGE, "hardware": OCHRE, "cafe": DENIM}


def small_shop(trade):
    """R3_A: the shop, and a store room where its owner slept."""
    f, c = Home(), SHOPFRONT[trade]
    f.boards(-5, 5, -2.5, 2.7, Y, tint(120, 112, 98) if trade == "grocer" else PINE)
    for a, b in ((-2.3, 0.55), (1.65, 2.3)):    # the ceiling is too low for a lintel over the gap
        f.wall((2.5, a), (2.5, b), Y, (), shade(c, 1.5), 2.09)
    till(f, -3.75, -1.45, Y, 2.0, c, trade == "cafe")
    if trade == "cafe":
        for k, (u, v) in enumerate(((-1.1, -0.95), (0.75, -1.0), (-1.1, 1.15), (0.85, 0.95))):
            seat(f, u, v, Y, k, 0.25 * k)
        f.stock(1.0, -2.28, Y, "+z", 1.4, 1.75, 0.3, OAK)
        brewer(f, -4.3, -1.15, Y + 0.98)
        f.m.box(R, -4.94, Y + 1.0, -2.3, -4.9, Y + 1.8, -1.5, SOOT, "-x")
        for k in range(3):    # the board of the day
            f.m.quad(R, [(-4.89, Y + 1.2 + 0.18 * k, -1.65 - 0.1 * k), (-4.89, Y + 1.2 + 0.18 * k, -2.2), (-4.89, Y + 1.25 + 0.18 * k, -2.2), (-4.89, Y + 1.25 + 0.18 * k, -1.65 - 0.1 * k)], LINEN)
    else:
        gondola(f, -1.3, -0.15, Y, 1.6, trade)
        gondola(f, 0.95, -0.15, Y, 1.6, trade)
        f.stock(0.2, -2.28, Y, "+z", 3.4, 1.8, 0.4, OAK if trade == "hardware" else STEEL)
        if trade == "hardware":
            tools_wall(f, 2.42, 0.1, Y, "-x", 1.6)
            for a in (-0.2, 0.2):    # a ladder against the store's wall
                f.m.beam(R, (2.1, Y, -1.35 + a), (2.4, Y + 1.9, -1.35 + a), 0.05, PINE)
            for k in range(5):
                f.m.beam(R, (2.15 + 0.05 * k, Y + 0.3 + 0.33 * k, -1.55), (2.15 + 0.05 * k, Y + 0.3 + 0.33 * k, -1.15), 0.035, PINE, 3)
            for k in range(3):    # brooms and spades by the door
                f.m.beam(R, (-4.7 + 0.14 * k, Y, 0.2 + 0.3 * k), (-4.92, Y + 1.5, 0.15 + 0.3 * k), 0.04, PINE, 3)
        else:
            for k in range(3):    # baskets
                f.m.box(R, -4.7 + 0.02 * k, Y + 0.1 * k, 0.3, -4.25 + 0.02 * k, Y + 0.1 * k + 0.2, 0.65, (RED, GREEN, RED)[k], "-y +y")
            f.mark(-4.5, 0.48, Y)
    display(f, 1.0, 2.28, Y, 1.65, trade)
    f.stock(4.78, -0.7, Y, "-x", 1.8, 1.8, 0.42, PINE)
    f.cot(3.1, -2.28, Y, "+z", 0.9, (PLUM, BRICK, SAGE)[len(trade) % 3], OAK, 1.95)
    f.heap(4.2, 1.7, Y, 1.0, 1.0, 1.05, CARD, len(trade))
    f.carton(-0.05, 1.5, Y, 0.5, 0.42, trade == "hardware")
    f.lamp(-3.7, 0.0, Y + 2.1, c, 0.25)
    f.lamp(0.0, 0.0, Y + 2.1, c, 0.2)
    f.lamp(3.6, 0.4, Y + 2.1, SOOT, 0.2)
    f.nailed(-4.96, 0.0, Y, "+x", 2.7, 1.8, 4, 20 + len(trade))
    f.litter(-2.7, 0.5, Y, "papers", 1.5, 1.3)
    f.litter(3.4, 0.6, Y, "blood", 0.9, 1.0)
    return f, [Space("shop", -4.8, 2.44, -2.3, 2.3, Y), Space("store", 2.56, 4.8, -2.3, 2.3, Y)]


def large_shop(trade):
    """R3_B: a deep shop floor, stock and the owner's bed behind the wall."""
    f, c = Home(), SHOPFRONT[trade]
    f.boards(-5, 5, -5, 5.2, Y, tint(120, 112, 98) if trade == "grocer" else OAK, 12)
    for a, b in ((-IN, -2.45), (-1.35, IN)):    # no lintel, as in the small shop
        f.wall((a, -1.9), (b, -1.9), Y, (), shade(c, 1.5), 2.09)
    till(f, -3.75, -0.2, Y, 2.0, c, trade == "cafe")
    if trade == "cafe":
        for k, (u, v) in enumerate(((-1.3, 1.7), (1.5, 0.6), (3.8, 0.7), (2.5, 2.9))):
            seat(f, u, v, Y, k, 0.3 * k)
        brewer(f, -4.3, 0.1, Y + 0.98)
    else:
        gondola(f, -1.35, 0.95, Y, 2.4, trade)
        gondola(f, 1.4, 0.95, Y, 2.4, trade)
        f.stock(4.78, 0.9, Y, "-x", 2.6, 1.8, 0.42, OAK if trade == "hardware" else STEEL)
        f.heap(3.2, 3.0, Y, 0.9, 0.9, 0.8, PINE if trade == "hardware" else CARD, 5)
    f.stock(2.6, -1.83, Y, "+z", 3.2, 1.8, 0.36, OAK if trade != "grocer" else STEEL)
    if trade == "hardware":
        tools_wall(f, -3.6, -1.82, Y, "+z", 2.0)
    display(f, 1.0, 4.78, Y, 2.4, trade)
    # behind the wall
    f.stock(2.6, -4.78, Y, "+z", 3.6, 1.8, 0.45, PINE)
    f.carton(4.2, -3.0, Y, 0.2, 0.55)
    f.cot(-4.28, -4.78, Y, "+z", 0.95, (PLUM, BRICK, SAGE)[len(trade) % 3])
    f.heap(0.7, -2.8, Y, 1.1, 1.0, 1.1, CARD, 7)
    if trade == "cafe":
        f.carton(-1.5, -4.2, Y, 0.9, 0.55)
    else:
        f.desk(-1.6, -4.4, Y, 1.2, 0.65, OAK, None, len(trade))
        f.chair(-1.5, -3.75, Y, np.pi + 0.3)
    f.carton(-2.9, -4.4, Y, 0.4)
    f.carton(2.6, -3.3, Y, 0.7, 0.5, False)
    f.carton(0.1, 3.1, Y, 0.5, 0.42, trade == "hardware")
    if trade != "cafe":
        f.coats(-2.7, 4.98, Y, "-z", 2)
    f.lamp(-3.6, 0.6, Y + 2.1, c, 0.25)
    f.lamp(0.0, 1.4, Y + 2.1, c, 0.2)
    f.lamp(0.0, -3.4, Y + 2.1, SOOT, 0.2)
    f.nailed(-4.96, 2.5, Y, "+x", 2.8, 1.8, 5, 30 + len(trade))
    f.litter(-3.0, 1.9, Y, "papers", 1.8, 1.4)
    f.litter(-1.9, -2.7, Y, "blood", 1.0, 1.3)
    f.rug(-3.0, -3.3, Y, 1.2, 1.0, SAGE, 0.1)
    return f, [Space("shop", -IN, IN, -1.84, IN, Y), Space("store", -IN, IN, -IN, -1.96, Y)]


# --- flats --------------------------------------------------------------------------------------

def flat(f, y, hu, v0, v1, top, s=1, style=0, door=False):
    """One storey's flat between the walls at -hu and hu, from the landing's edge `v0` to the front `v1`:
    kitchen, table and sofa on one side, a wash corner and the bed on the other. `s` = -1 mirrors it.
    `door`: the front door opens here, keep the middle clear."""
    face = lambda n: n if s > 0 else FLIP[n]
    tone = (SAGE, BRICK, DENIM, MUSTARD, PLUM)[style % 5]
    split = v0 + 1.7
    for a, b, c, d, lay in ((-hu, 0.0, v0 + 0.6, v1, shade(OAK, 0.6)), (hu - 2.45, hu, split, v1, shade((PLUM, SAGE)[style % 2], 0.55))):
        a, b = sorted((s * a, s * b))    # worn lino, and a carpet by the bed
        f.m.quad(R, [(a, y + 0.008, d), (b, y + 0.008, d), (b, y + 0.008, c), (a, y + 0.008, c)], lay)
    f.wall((s * (hu - 2.45), split), (s * hu, split), y, (), CREAM, top - y)
    f.toilet(s * (hu - 1.75), split - 0.07, y, "-z", style % 2 == 0)
    f.shower(s * (hu - 0.02), v0 + 0.75, y, face("-x"))
    f.wardrobe(s * (hu - 1.75), split + 0.07, y, "+z", 1.1, (OAK, PINE, tint(140, 150, 160))[style % 3], ajar=style % 2 == 0)
    f.cot(s * (hu - 0.5), v1 - 0.02, y, "-z", 0.95, tone, (OAK, STEEL)[style % 2], min(2.0, v1 - split - 0.75))
    f.kitchen(s * -(hu - 0.02), v0 + 1.35, y, face("+x"), 1.8, (CREAM, SAGE, STEEL)[style % 3], False, style)
    a = -1.75 if door else -1.3
    if style % 2:
        f.telly(s * a, v1 - 0.02, y, "-z", style % 4 == 1)
        f.rug(s * a, v1 - 1.1, y, 1.5, 1.0, tone)
        f.carton(s * (a - 0.9), v1 - 0.6, y, 0.4, 0.42, style % 4 == 1)
    else:
        f.mesh("sofa", s * a, y, v1 - 0.45, np.pi, tone=((0.7, 1.1, 1.0), (1, 1, 1), (0.8, 0.9, 1.3))[style // 2 % 3])
        f.rug(s * a, v1 - 1.4, y, 1.6, 1.0, tone)
    f.desk(s * -0.95, v0 + 1.75, y, 1.1, 0.7, (OAK, PINE)[style % 2], (LINEN, None)[style % 2], style)
    f.chair(s * -1.2, v0 + 1.15, y, 0.15)
    if style % 3 == 1:
        f.fallen(s * -0.6, v0 + 2.6, y, 1.2)
    elif style % 2:
        f.chair(s * -0.8, v0 + 2.35, y, np.pi - 0.2)
    f.lamp(s * -0.95, v0 + 1.75, top, tone, 0.35)
    p, q = ((0.6, 0.5), (0.5, 3.0), (-1.9, 0.5))[style % 3]
    f.litter(s * p, v0 + q, y, "blood" if style % 3 == 0 else "papers", 0.8 if style % 3 == 0 else 1.2, 0.9)
    if style % 2:
        f.frame(s * (hu - 0.03), split + 0.75, y + 1.55, face("-x"), 0.55, 0.4, tone, 0.04)
    if style % 3 == 2:    # the window planked up
        f.nailed(s * hu, 2.37, y + 0.8, face("-x"), 1.3, 1.3, 3, style)


def lobby(f, y, hu, v0, v1, top, style=0):
    """The ground floor of a block: letter boxes, a porter's desk, a pram, the barricade nobody finished."""
    m = f.m
    with f.put(-hu, v0 + 1.4, y, "+x", 1.8, 0.24, 1.65):    # letter boxes, some forced
        m.box(R, -0.9, 0.55, 0.0, 0.9, 1.65, 0.22, SOOT, "-z")
        for k in range(12):
            a, b = -0.86 + 0.295 * (k % 6), 0.6 + 0.52 * (k // 6)
            if k % 5 != 3:
                m.quad(R, [(a, b, 0.225), (a + 0.26, b, 0.225), (a + 0.26, b + 0.46, 0.225), (a, b + 0.46, 0.225)], shade(OCHRE, 0.8 + 0.1 * (k % 4)))
        m.box(R, -0.9, 0.0, 0.0, 0.9, 0.55, 0.16, OAK, "-z -y")
    till(f, 2.3, v0 + 1.3, y, 1.9, OAK)
    f.chair(2.5, v0 + 0.85, y, 0.3)
    f.stock(hu - 0.02, v1 - 1.35, y, "-x", 1.6, 1.85, 0.4, OAK, "bookcase")
    f.mesh("sofa", -2.55, y, v1 - 0.45, np.pi, tone=(0.7, 0.9, 0.8))
    u, v = -1.5, v0 + 1.9    # what was dragged down to block the door
    if style == 0:    # a mattress on edge against a table on its side
        f.stop(u - 0.8, u + 0.8, v - 0.2, v + 0.2, y, y + 1.0)
        m.box(R, u - 0.8, y, v - 0.18, u + 0.8, y + 0.85, v - 0.12, OAK, "-y")
        for a in (-0.7, 0.7):
            for t in (0.12, 0.7):
                m.beam(R, (u + a, y + t, v - 0.12), (u + a, y + t, v + 0.2), 0.06, shade(OAK, 0.7), 4, True)
        m.quad(R, [(u - 0.7, y, v - 0.32), (u + 0.75, y, v - 0.36), (u + 0.7, y + 0.98, v - 0.2), (u - 0.78, y + 0.94, v - 0.2)][::-1], LINEN)
    else:
        f.heap(u, v, y, 1.1, 0.8, 1.0, CARD, 11)
    with m.at(1.45, y, v1 - 1.0, 0.5):    # a pram
        m.box(R, -0.25, 0.45, -0.38, 0.25, 0.75, 0.38, DENIM, "+y")
        m.quad(R, [(-0.23, 0.6, 0.36), (0.23, 0.6, 0.36), (0.23, 0.6, -0.36), (-0.23, 0.6, -0.36)], LINEN)
        m.sheet(R, [(-0.25, 0.75, -0.05), (0.25, 0.75, -0.05), (0.25, 1.05, -0.3), (-0.25, 1.05, -0.3)], shade(DENIM, 1.2))
        m.sheet(R, [(-0.25, 1.05, -0.3), (0.25, 1.05, -0.3), (0.25, 0.75, -0.4), (-0.25, 0.75, -0.4)], shade(DENIM, 1.1))
        for a in (-0.27, 0.27):
            m.beam(R, (a, 0.1, 0.3), (a, 1.0, 0.62), 0.03, STEEL, 3)
            for b in (-0.28, 0.28):
                m.quad(R, [(a, 0.0, b), (a, 0.13, b - 0.13), (a, 0.26, b), (a, 0.13, b + 0.13)][:: 1 if a < 0 else -1], SOOT)
    f.mark(1.45, v1 - 1.0, y, 0.35)
    f.rug(0.0, v1 - 1.6, y, 1.4, 1.8, SOOT, 0.03)
    m.box(R, 1.0, y + 1.1, v1 - 0.03, 2.0 - 0.4, y + 1.8, v1, OCHRE, "+z")
    m.picture("poster_evac", 1.15, y + 1.5, v1 - 0.035, 0.26, 0.36, "-z")
    m.picture("poster_missing", 1.45, y + 1.4, v1 - 0.035, 0.24, 0.32, "-z")
    f.lamp(0.0, v0 + 2.2, top, MUSTARD, 0.3)
    f.litter(-1.2, v0 + 0.9, y, "papers", 1.8, 1.3)
    f.litter(0.6, v0 + 1.6, y, "blood", 1.0, 1.2)


def towers():
    out = []
    for name, floors in BLOCKS.items():
        _, shell, route = block(floors, furnished=False)
        hu, v0, v1 = 3.72, -1.62, 3.72
        for look, first in (("a", 0), ("b", 3)):
            f, spaces = Home(), []
            for k in range(floors):
                y = 0.06 + 3.0 * k
                if k == 0:
                    lobby(f, y, hu, v0, v1, y + 2.8, first)
                else:
                    flat(f, y, hu, v0, v1, y + 2.8, 1 if (k + first) % 2 else -1, k - 1 + first)
                spaces.append(Space("lobby" if k == 0 else f"flat_{k}", -hu, hu, -2.6, v1, y))
            starts = [(0.0, 3.1, 0.06)] + [(2.18, -2.1, 0.06 + 3.0 * k) for k in range(1, floors)]
            out.append(area(f"Int_{name}_more_{look}", f, name, shell, spaces, starts, look))
    return out


OLD_BLOCKS = {    # host: (half inside, front wall, landing's edge, floors, ceilings, door's middle, stair head)
    "building 1_building 1 side_0.001": (3.46, 3.45, -1.3, (0.06, 3.2), (3.0, 6.12), 0.0, 2.72),
    "building 4_building 4 side_0.001": (3.96, 3.98, -1.85, (0.46, 3.05), (2.9, 5.59), 1.0, 1.38),
    "building 5_building 5.side_0.001": (3.53, 3.43, -1.4, (0.06, 3.2), (3.0, 5.76), 1.1, 2.65),
}


def old_blocks():
    out = []
    for host, (hu, v1, v0, levels, tops, door, head) in OLD_BLOCKS.items():
        shell = shell_of(host, 4.9, 4.9)
        for look, first in (("a", 0), ("b", 3)):
            f, spaces = Home(), []
            for k, (y, top) in enumerate(zip(levels, tops)):
                flat(f, y, hu, v0, v1, top, 1, first + k, k == 0)
                spaces.append(Space(("ground", "upper")[k], -hu, hu, v0 - 1.0, v1, y))
            starts = [(door, v1 - 0.6, levels[0]), (head, v0 - 0.5, levels[1])]
            out.append(area(f"Int_b{host[9]}_more_{look}", f, host, shell, spaces, starts, look))
    return out


# --- the old farmhouse --------------------------------------------------------------------------

def farmhouse():
    """Two rooms: the stove, the corner table and the dresser; behind the inner door the bed and the tools."""
    f, y = Home(), FARM_FLOOR + 0.02
    m, top = f.m, FARM_FLOOR + 2.55
    (a0, a1, b0, b1), (c0, c1, d0, d1) = FARM_ROOMS["main"], FARM_ROOMS["annex"]
    f.boards(a0, a1, b0, b1, y + 0.035, OAK, 10)
    f.boards(c0, c1, d0, d1, y + 0.035, PINE, 8)
    with f.put(0.9, b0 + 0.04, y, "+z", 1.7, 1.5, 1.85):    # the masonry stove with its bread oven and flue
        m.box(R, -0.85, 0.0, 0.0, 0.85, 0.75, 1.5, LINEN, "-y -z")
        m.box(R, -0.75, 0.75, 0.0, 0.75, 1.75, 1.25, shade(LINEN, 0.9), "-y -z")
        m.box(R, -0.8, 1.75, 0.0, 0.8, 1.85, 1.3, BRICK, "-z")
        m.box(R, -0.35, 1.85, 0.1, 0.35, 2.5, 0.75, shade(LINEN, 0.8), "-y +y")
        m.quad(R, [(-0.3, 0.14, 1.505), (0.3, 0.14, 1.505), (0.3, 0.55, 1.505), (-0.3, 0.55, 1.505)], SOOT)
        m.quad(R, [(-0.28, 0.95, 1.255), (0.28, 0.95, 1.255), (0.2, 1.4, 1.255), (-0.2, 1.4, 1.255)], SOOT)
        m.sheet(R, [(0.3, 0.12, 1.51), (0.62, 0.12, 1.8), (0.62, 0.57, 1.8), (0.3, 0.57, 1.51)], DARK)
        m.drum(R, -0.5, 1.37, 0.75, 0.97, 0.12, SOOT, 6)
        m.drum(R, 0.45, 1.38, 0.75, 0.88, 0.13, STEEL, 6, False)
        for k in range(3):    # socks hung to dry
            m.sheet(R, [(-0.55 + 0.3 * k, 1.35, 1.29), (-0.42 + 0.3 * k, 1.35, 1.31), (-0.44 + 0.3 * k, 1.72, 1.31), (-0.55 + 0.3 * k, 1.72, 1.31)], (BRICK, SAGE, CREAM)[k])
    with f.put(2.35, b0 + 0.04, y, "+z", 1.0, 0.5, 0.9):    # firewood
        for k in range(10):
            r, t = divmod(k, 4)
            if k != 7:
                m.beam(R, (-0.37 + 0.24 * t + 0.06 * (r % 2), 0.12 + 0.21 * r, 0.02), (-0.37 + 0.24 * t + 0.06 * (r % 2), 0.12 + 0.21 * r, 0.46), 0.21, (PINE, OAK, BARE)[k % 3], 6)
                m.quad(R, [(-0.45 + 0.24 * t + 0.06 * (r % 2), 0.05 + 0.21 * r, 0.465), (-0.29 + 0.24 * t + 0.06 * (r % 2), 0.05 + 0.21 * r, 0.465),
                           (-0.29 + 0.24 * t + 0.06 * (r % 2), 0.19 + 0.21 * r, 0.465), (-0.45 + 0.24 * t + 0.06 * (r % 2), 0.19 + 0.21 * r, 0.465)], SAND)
    f.stock(-2.3, b0 + 0.04, y, "+z", 1.7, 1.9, 0.42, OAK)    # the dresser
    f.desk(3.55, 2.2, y, 1.5, 0.85, OAK, BRICK, 1)
    f.bench(4.62, 2.2, y, 1.9, "z", OAK)
    f.bench(3.55, 3.5, y, 1.5, "x", OAK)
    f.chair(2.5, 1.9, y, -1.9)
    f.basin(4.86, -2.9, y, "-x")
    f.mesh("armchair", 0.55, y, 0.35, 0.1, tone=(0.75, 0.8, 0.6))    # it faces the front door, spent shells beside it
    for k in range(4):
        with m.at(1.15 + 0.07 * (k * 5 % 7), y + 0.05, 0.7 + 0.08 * (k * 3 % 5), k):
            m.box(R, -0.03, 0, -0.012, 0.03, 0.025, 0.012, RED if k % 2 else MUSTARD, "-y")
    f.rug(-1.6, -1.2, y + 0.035, 2.0, 1.4, BRICK)
    f.rug(0.72, 2.75, y + 0.035, 1.1, 0.7, SAND, 0.15)    # the door mat
    with f.put(-3.8, 2.75, y, "+x", 1.1, 0.55, 0.5):    # a chest
        m.box(R, -0.55, 0.0, 0.0, 0.55, 0.36, 0.55, shade(OAK, 0.9), "-y -z")
        m.box(R, -0.57, 0.36, 0.0, 0.57, 0.5, 0.57, OAK, "-y -z")
        for a in (-0.35, 0.35):
            m.box(R, a - 0.03, 0.0, 0.55, a + 0.03, 0.5, 0.585, DARK, "-z -y")
    f.coats(-1.0, b1 - 0.02, y, "-z", 3)
    for k in range(3):    # herbs and onions on a beam
        m.drum(R, 2.4 + 0.45 * k, -1.2, top - 0.5 - 0.06 * (k % 2), top - 0.12, 0.09, (SAGE, OCHRE, GREEN)[k % 3], 4, False, 0.02)
    m.beam(R, (a0, top - 0.1, -1.2), (a1, top - 0.1, -1.2), 0.14, OAK)
    m.beam(R, (a0, top - 0.1, 1.6), (a1, top - 0.1, 1.6), 0.14, OAK)
    f.lamp(3.55, 2.2, top, MUSTARD, 0.5)
    f.frame(4.84, 0.0, y + 1.5, "-x", 0.7, 0.5, SAGE, 0.04)
    # the back room
    f.cot(c0 + 0.62, d0 + 0.04, y, "+z", 1.15, PLUM, OAK, 2.05)
    f.wardrobe(-7.65, d0 + 0.04, y, "+z", 1.0, OAK, 1.85)
    f.drawers(-4.55, d0 + 0.04, y, "+z", 1.0, 0.85, OAK)
    with f.put(-7.0, d1 - 0.04, y, "-z", 2.2, 0.65, 0.9):    # the work bench under the windows
        m.box(R, -1.1, 0.8, 0.0, 1.1, 0.9, 0.65, PINE, "-z")
        for a in (-0.95, 0.95):
            m.box(R, a - 0.06, 0.0, 0.06, a + 0.06, 0.8, 0.6, shade(PINE, 0.7), "-y +y")
        m.box(R, -0.95, 0.2, 0.08, 0.95, 0.24, 0.58, shade(PINE, 0.8), "-z")
        m.box(R, -0.7, 0.9, 0.4, -0.45, 1.05, 0.68, STEEL, "-y")
        m.beam(R, (-0.7, 0.96, 0.76), (-0.45, 0.96, 0.76), 0.03, SOOT, 3)
        m.beam(R, (0.2, 0.92, 0.2), (0.6, 0.92, 0.45), 0.04, PINE, 3)
        m.box(R, 0.55, 0.9, 0.38, 0.72, 0.98, 0.46, SOOT, "-y")
        f.tin(0.0, 0.3, 0.9, RED)
        f.carton(0.4, 0.3, 0.24, 0.1, 0.36, False)
        f.marks.pop()    # under the bench
    for k in range(4):    # fork, spade, scythe, broom on their pegs
        b = 1.1 + 0.4 * k
        m.beam(R, (a0 - 0.12, y + 0.45, b), (a0 - 0.12, y + 1.75, b + 0.03), 0.035, PINE, 3)
        m.quad(R, [(a0 - 0.1, y + 0.2, b - 0.1), (a0 - 0.1, y + 0.2, b + 0.1), (a0 - 0.1, y + 0.48, b + 0.08), (a0 - 0.1, y + 0.48, b - 0.08)], (STEEL, SOOT, STEEL, SAND)[k])
    f.heap(-4.75, 2.4, y, 1.0, 1.0, 0.8, SAND, 3)
    f.rug(-7.0, -1.2, y + 0.035, 1.6, 1.1, SAGE)
    f.nailed(c0 + 0.05, 0.95, y + 0.75, "+x", 1.1, 1.2, 3, 41)
    f.fallen(-5.6, 0.9, y + 0.035, 0.8)
    f.suitcase(c0 + 0.62, -1.8, y + 0.54, 1.3)
    f.lamp(-6.6, 0.0, top, SAGE, 0.4)
    f.litter(-1.2, 1.2, y + 0.035, "papers", 1.6, 1.2)
    f.litter(-5.6, -1.3, y + 0.035, "blood", 1.1, 1.2)
    shell = farmhouse_layout()[0]
    spaces = [Space("main_room", a0 + 0.06, a1, b0, b1, y), Space("back_room", c0, c1 - 0.06, d0, d1, y)]
    return area("Int_farm_more", f, "house_Material_0", shell, spaces, [(0.72, 3.0, y)])


# --- all of them --------------------------------------------------------------------------------

HOUSES = {"R2_A_10x5_shed_slab": cabin_a, "R2_B_10x5_flat_slab": cabin_b, "R2_C_10x10_gable_slab": gable_house,
          "R2_D_10x10_steep_slab": steep_house, "R2_E_15x10_gable_slab": big_house, "R2_F_15x5_shed_slab": longhouse}
SHOPS = {"R3_A_10x5_shop_slab": small_shop, "R3_B_10x10_shop_slab": large_shop}


def areas():
    out = []
    for host, make in {**HOUSES, **SHOPS}.items():
        wide, deep = (7.8 if "15x" in host else 5.3), (5.3 if "x10_" in host else 2.8)
        shell, start = shell_of(host, wide, deep), [(-6.25 if wide > 6 else -3.75, deep - 1.2, Y)]
        for look in SHOPFRONT if host in SHOPS else [""]:
            f, spaces = make(look) if look else make()
            out.append(area(f"Int_{host[:4]}_more" + (f"_{look}" if look else ""), f, host, shell, spaces, start, look))
    return out + towers() + old_blocks() + [farmhouse()]
