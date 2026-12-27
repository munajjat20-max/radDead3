#!/usr/bin/env python3
"""The island's stories: hand-placed scenes, each meant to be understood at a glance.

    python tools/world_scenes.py

Run after world_streets.py and before world_variants.py. Every scene is one `Sc_` model of its own,
laid over the ground (or the road, or a bridge deck) point by point, with a collider under each
solid thing. Scenes on roads leave a gap a car can drive through.
"""
import numpy as np
from scipy.spatial import cKDTree

import concept
from add_blocks import save_instances
from add_landmarks import Island
from add_services import Room
from fix_buildings import KIT, ROUTES, SOLIDS, read_csv, solid_row, to_local, to_world, write_csv
from glb_edit import Glb, compact
from grow_island import FARMHOUSE, corners
from rework_map import HELIPAD, PLACES, PRISON, box_distance
from world_kit import DARK, METAL, Model, tint
from world_landmarks import (BLUE, CONCRETE, GREEN, OLIVE, RED, RUST, SAND, TIMBER, WHITE, YELLOW, container, crates, quarry_plant,
                             sandbags, tent, tube, watchtower)
from world_props import (SOOT, ambulance, army_truck, bag, board, bus, drums, fire_engine, floodlight, jersey, planks_wall,
                         police_car, sedan, trestle)

EARTH, ASH = tint(84, 68, 52), (0.05, 0.047, 0.045)


class Scene:
    """A model and its colliders under construction."""

    def __init__(self):
        self.m, self.solid = Model(), []

    def stop(self, *box):
        self.solid.append(box)

    def turned(self, boxes, u, v, yaw):
        """Colliders of a thing built at the origin and set down at (u, v, yaw)."""
        for u0, u1, v0, v1, base, top in boxes:
            self.solid.append((u, v, yaw, u0, u1, v0, v1, base, top))

    def put(self, maker, u, v, yaw=0.0, *args, **kw):
        with self.m.at(u, 0, v, yaw):
            self.turned(maker(self.m, *args, **kw) or [], u, v, yaw)

    def tent(self, u, v, yaw=0.0, half=(2.0, 2.6), **kw):
        tent(self.m, u, v, yaw, half=half, **kw)
        w, d = half    # walls only: tents are open at the front
        self.turned([(-w - 0.1, -w + 0.1, -d, d, -0.3, 1.2), (w - 0.1, w + 0.1, -d, d, -0.3, 1.2), (-w, w, -d - 0.1, -d + 0.1, -0.3, 1.6)], u, v, yaw)

    def jersey(self, u, v, yaw=0.0):
        jersey(self.m, u, v, yaw)
        self.turned([(-1.0, 1.0, -0.3, 0.3, -0.3, 0.9)], u, v, yaw)

    def bags(self, a, b, rows=3, seed=0):
        self.solid += sandbags(self.m, a, b, rows, seed=seed)

    def crates(self, u, v, n=3, colour=OLIVE, seed=0):
        self.solid.append(crates(self.m, u, v, n, colour, seed))

    def drums(self, *spots):
        drums(self.m, spots)
        for u, v in spots:
            self.stop(u - 0.3, u + 0.3, v - 0.3, v + 0.3, -0.3, 0.9)

    def fence(self, a, b, y=1.0, wired=True):
        """Chain-link on posts along u or v."""
        a, b = np.array(a, float), np.array(b, float)
        length = np.linalg.norm(b - a)
        n = max(1, int(round(length / 2.5)))
        along = "x" if abs(b[0] - a[0]) > abs(b[1] - a[1]) else "z"
        for k in range(n):
            p, q = a + (b - a) * k / n, a + (b - a) * (k + 1) / n
            c = (p + q) / 2
            self.m.both("fence", c[0], y, c[1], length / n, 2 * y, along)
            if wired:
                self.m.both("wire", c[0], 2 * y + 0.2, c[1], length / n, 0.6, along)
            self.m.post("RD_render", p[0], p[1], 0.0, 2 * y + 0.4, 0.08, METAL)
        self.m.post("RD_render", b[0], b[1], 0.0, 2 * y + 0.4, 0.08, METAL)
        lo, hi = np.minimum(a, b) - 0.08, np.maximum(a, b) + 0.08
        self.stop(lo[0], hi[0], lo[1], hi[1], -0.3, 2 * y)

    def flat(self, name, u, v, w, h):
        self.m.picture(name, u, 0.05, v, w, h, "+y")

    def patch(self, u, v, w, d, colour, y=0.04):
        """A dark or bare patch of ground with ragged corners."""
        self.m.quad("RD_render", [(u - w / 2, y, v + d * 0.42), (u + w * 0.4, y, v + d / 2), (u + w / 2, y, v - d * 0.38), (u - w * 0.38, y, v - d / 2)], colour)

    def luggage(self, u, v, n, seed=0):
        """Suitcases and bags people let fall."""
        rng = np.random.default_rng(seed)
        for _ in range(n):
            p, q = rng.normal(0, 1.1, 2)
            with self.m.at(u + p, 0, v + q, rng.uniform(0, 6.3)):
                w, h, d = rng.uniform(0.25, 0.4), rng.uniform(0.18, 0.5), rng.uniform(0.12, 0.22)
                self.m.box("RD_render", -w, 0.0, -d, w, h, d, (RED, BLUE, SAND, GREEN, DARK, TIMBER)[rng.integers(6)], "-y")


# --- the scenes, each in its own frame (front +v) ---------------------------------------------

def triage():
    """The hospital's forecourt: they treated people outside, then stopped."""
    s = Scene()
    s.put(ambulance, 5.7, 11.2, np.pi + 0.12)
    s.tent(-5.6, 11.0, 0.35, (1.9, 2.4), colour=tint(150, 152, 138), cross=True, high=2.5)
    r = Room()    # beds stand on the forecourt
    r.bed(-5.2, 10.6, 0.03, bloody=True)
    r.bed(-2.7, 9.6, 0.03)
    r.drip(-3.4, 9.0, 0.03)
    for mat, (pos, _, uv, colour, _) in r.m.parts.items():
        for p, t, c in zip(pos, uv, colour):
            s.m.quad(mat, p, c[0, :3], t)
    s.solid += r.solid
    for k, u in enumerate((0.9, 1.9, 2.9, 3.6)):
        bag(s.m, u + 0.1 * (k % 2), 13.2 + 0.1 * k, 0.06 * (k - 1), high=0.34)
    bag(s.m, 2.4, 11.0, 1.2, WHITE)
    board(s.m, "triage", -2.1, 14.0, 2.6, 0.34, 1.75, 0.1)
    for u in (-7.4, -4.6):
        trestle(s.m, u, 14.6, 0.05 * u)
        s.stop(u - 1.1, u + 1.1, 14.4, 14.8, -0.3, 0.95)
    s.flat("blood", 1.7, 11.9, 1.8, 2.4)
    s.flat("papers", -1.2, 12.3, 3.0, 2.2)
    floodlight(s.m, -3.0, 13.2, 0.4)
    return s


def last_stand():
    """City A's police held a ring of sandbags on their own doorstep."""
    s = Scene()
    s.bags((-4.9, 7.2), (-1.3, 7.2), 3, 1)
    s.bags((1.3, 7.2), (4.9, 7.2), 3, 2)
    s.bags((-4.9, 5.4), (-4.9, 7.0), 3, 3)
    s.put(police_car, -4.4, 9.9, 1.35)
    s.put(police_car, 5.0, 10.2, -1.0)
    s.drums((1.9, 6.4))
    s.crates(3.6, 5.6, 2)
    s.flat("papers", 0.3, 9.4, 2.6, 2.0)
    s.flat("blood", -2.6, 5.9, 1.4, 1.6)
    bag(s.m, -3.2, 5.6, 1.5, tint(48, 58, 82))
    trestle(s.m, 0.4, 11.0, 0.25)
    s.turned([(-1.1, 1.1, -0.2, 0.2, -0.3, 0.95)], 0.4, 11.0, 0.25)
    return s


def overrun():
    """City B's police: a truck came through the barrier and stopped against the wall."""
    s = Scene()
    s.put(army_truck, 3.2, 9.4, np.pi - 0.3)
    s.jersey(-3.4, 8.6, 0.1)
    s.jersey(0.0, 9.6, 1.1)
    s.jersey(-5.6, 9.0, -0.5)
    s.put(sedan, -4.6, 6.0, 1.7, SOOT, burnt=True)
    s.patch(-4.6, 6.2, 5.5, 4.0, ASH)
    s.flat("blood", 0.4, 6.6, 1.8, 2.0)
    s.flat("papers", -0.6, 11.0, 2.8, 2.0)
    return s


def engine_out():
    """The fire engine never left: hoses run out, the crew's gear on the ground."""
    s = Scene()
    s.put(fire_engine, -4.6, 9.2, 0.08)
    for a, b in (((-3.2, 6.6), (-0.8, 8.8)), ((-0.8, 8.8), (1.6, 8.2)), ((1.6, 8.2), (3.0, 10.6)), ((3.0, 10.6), (5.4, 11.4))):
        s.m.beam("RD_render", (a[0], 0.08, a[1]), (b[0], 0.08, b[1]), 0.11, tint(150, 134, 96), 6)
    for u, v in ((2.4, 7.2), (3.1, 7.0), (3.8, 7.3)):
        s.m.box("RD_render", u - 0.16, 0.03, v - 0.14, u + 0.02, 0.36, v + 0.14, DARK, "-y")
        s.m.box("RD_render", u + 0.05, 0.03, v - 0.12, u + 0.22, 0.34, v + 0.16, DARK, "-y")
        s.m.drum("RD_render", u + 0.05, v + 0.5, 0.03, 0.22, 0.17, YELLOW, 6)
    s.flat("blood", 4.6, 11.6, 1.6, 1.8)
    return s


def checkpoint():
    """The evacuation checkpoint on the way to the ferry: chicane, search pens, buses that never went.
    The road runs along v; the way in is from -v."""
    s = Scene()
    for v, u in ((-14.0, -2.6), (-14.0, -4.6), (-7.0, 2.6), (-7.0, 4.6), (0.0, -2.6), (0.0, -4.6)):
        s.jersey(u, v)
    s.put(bus, 7.2, 10.5, 0.05)
    s.put(bus, -7.4, 15.5, np.pi - 0.04, BLUE, WHITE)
    s.put(army_truck, 8.2, -4.0, 0.1)
    s.tent(-8.6, -6.0, np.pi / 2, colour=OLIVE)
    s.tent(-8.6, 0.6, np.pi / 2, colour=OLIVE, cross=True)
    s.fence((-6.0, 4.0), (-6.0, 11.0))
    s.fence((-11.0, 4.0), (-6.0, 4.0))
    s.fence((-11.0, 4.0), (-11.0, 9.0))
    s.bags((5.2, -10.0), (9.4, -10.0), 4, 4)
    s.bags((5.2, -9.7), (5.2, -7.6), 4, 5)
    s.solid += watchtower(s.m, 9.0, -14.5, 4.0)
    board(s.m, "check", -6.4, -16.5, 3.2, 0.42, 2.4, np.pi)
    board(s.m, "stop", 6.0, -12.4, 3.4, 0.42, 1.9, np.pi)
    board(s.m, "evac", 5.6, 3.4, 3.0, 0.4, 2.3, np.pi)
    for u, v, a in ((-5.4, -11.5, 2.4), (5.4, 0.8, -2.0)):
        floodlight(s.m, u, v, a)
    s.luggage(-8.4, 7.0, 14, 1)
    s.luggage(2.2, 4.0, 7, 2)
    s.crates(6.6, -8.4, 4)
    s.flat("papers", -1.0, -4.0, 3.4, 2.6)
    s.flat("papers", 1.6, 7.4, 3.4, 2.6)
    s.flat("blood", -8.0, 9.6, 1.8, 2.0)
    bag(s.m, -9.6, 9.6, 0.4)
    bag(s.m, -8.7, 9.9, 0.3)
    return s


def bridge():
    """The roadblock on the bridge that did not hold. The road runs along v. All of it is between the
    railings (`bridges.py` checks), shoved aside enough to leave one lane."""
    s = Scene()
    s.put(army_truck, -2.0, 1.0, 0.07)
    for u, v, a in ((3.4, -4.4, 1.15), (3.2, -6.4, 1.3), (3.6, 0.4, 1.5)):
        s.jersey(u, v, a)
    s.put(sedan, 2.6, -10.0, 0.1, BLUE, doors=True)
    s.put(sedan, -2.5, -8.4, -0.1, SOOT, burnt=True)
    s.patch(-1.8, -8.4, 3.4, 5.2, ASH)
    s.put(sedan, 2.57, -16.2, -0.1, SAND)    # any nearer the middle and a long van cannot get through
    s.m.both("wire", -1.4, 0.35, -5.2, 3.6, 0.8)
    s.flat("blood", 0.4, -3.4, 1.8, 2.2)
    s.luggage(0.4, -13.0, 8, 3)
    s.bags((-3.0, 6.2), (-0.8, 6.2), 3, 6)
    board(s.m, "stop", -2.2, -3.2, 2.4, 0.32, 1.8, np.pi)
    return s


def pile_up():
    """A bus across both lanes, and everyone behind it who braked too late. The road runs along v."""
    s = Scene()
    s.put(bus, 0.9, 2.4, 1.15, SOOT, burnt=True)
    for u, v, a, c, burnt in ((-1.6, -4.2, 0.5, SOOT, True), (1.9, -5.4, -0.25, SOOT, True), (-0.4, -9.2, 0.15, RUST, False), (2.2, -11.0, 0.05, GREEN, False)):
        s.put(sedan, u, v, a, c, burnt=burnt, doors=not burnt)
    s.patch(0.4, -1.0, 8.5, 13.0, ASH)
    s.patch(-1.4, 5.8, 5.0, 4.0, ASH)
    s.flat("papers", -2.6, -12.0, 2.6, 2.0)
    s.flat("blood", -2.4, -8.0, 1.2, 1.8)
    s.luggage(-2.9, -10.6, 5, 4)
    for u, v in ((-3.0, 0.0), (3.6, 7.4)):
        s.m.beam("RD_render", (u - 0.35, 0.12, v), (u + 0.35, 0.12, v), 0.62, (0.04, 0.04, 0.042), 8, True)
    return s


def farm():
    """The farm that held out. Built round the farmhouse; its gate is at +v."""
    s = Scene()
    m = s.m
    for k, (a, b) in enumerate((((-15.0, -13.0), (12.0, -13.0)), ((-15.0, 14.0), (-4.0, 14.0)), ((0.0, 14.0), (12.0, 14.0)), ((-15.0, -13.0), (-15.0, 14.0)), ((12.0, -13.0), (12.0, 14.0)))):
        planks_wall(m, a, b, 2.3, 20 + k)
        lo, hi = np.minimum(a, b) - 0.1, np.maximum(a, b) + 0.1
        s.stop(lo[0], hi[0], lo[1], hi[1], -0.5, 2.2)
        steps = int(np.hypot(b[0] - a[0], b[1] - a[1]) // 5)
        for j in range(steps + 1):    # stakes leaning out
            p = np.array(a) + (np.array(b) - a) * j / max(steps, 1)
            out = np.sign(p - (-1.5, 0.5)) * (abs(a[0] - b[0]) < 0.1, abs(a[1] - b[1]) < 0.1)
            m.beam("RD_render", (p[0], 0.0, p[1]), (p[0] + out[0] * 1.2, 1.3, p[1] + out[1] * 1.2), 0.1, TIMBER)
    s.put(army_truck, 1.8, 11.2, np.pi / 2 + 0.1, RUST, canvas=False)
    s.solid += watchtower(m, 9.4, 11.2, 3.6)
    board(m, "farm", -7.6, 15.0, 4.6, 0.58, 1.6)
    for k in range(4):    # the garden, still in rows
        m.box("RD_render", -13.6, 0.0, 8.0 + 1.3 * k, -6.2, 0.18, 8.7 + 1.3 * k, EARTH, "-y")
        for u in np.arange(-13.2, -6.3, 0.9):
            m.drum("RD_render", u, 8.35 + 1.3 * k, 0.18, 0.55 + 0.12 * ((k + int(u)) % 3), 0.24, tint(74, 88, 52), 4, False, 0.0)
    s.drums((8.8, -11.2), (9.5, -11.5), (10.2, -11.1))
    m.sheet("RD_sheet", [(8.0, 1.9, -10.2), (11.0, 1.9, -10.2), (11.0, 2.5, -12.4), (8.0, 2.5, -12.4)], RUST)    # rain catch
    for u in (8.1, 10.9):
        m.post("RD_render", u, -10.3, 0.0, 1.9, 0.1, TIMBER)
    for k, u in enumerate((-13.4, -12.0, -10.6)):    # three graves behind the house, the last one small
        size = 1.0 if k < 2 else 0.6
        m.drum("RD_render", u, -11.0, 0.0, 0.32, 0.85 * size, EARTH, 6, False, 0.0)
        m.beam("RD_render", (u, 0.0, -11.9), (u, 1.0 * size + 0.2, -11.9), 0.08, TIMBER)
        m.beam("RD_render", (u - 0.32 * size, 0.85 * size, -11.9), (u + 0.32 * size, 0.85 * size, -11.9), 0.08, TIMBER)
    for k in range(8):    # split logs by the wall
        m.beam("RD_render", (-14.6, 0.16 + 0.28 * (k // 4), -7.0 + 0.32 * (k % 4)), (-13.2, 0.16 + 0.28 * (k // 4), -7.0 + 0.32 * (k % 4)), 0.28, TIMBER, 6, True)
    s.stop(-14.7, -13.1, -7.2, -5.8, -0.3, 0.6)
    return s


def last_boat():
    """The end of the pier: queue rails, a mountain of luggage, the sign that promised a ferry."""
    s = Scene()
    for v in (6.0, 9.0):
        s.fence((-6.5, v), (6.0, v), 0.6, False)
    board(s.m, "evac", -4.5, 13.0, 4.4, 0.56, 2.6, np.pi)
    board(s.m, "quarantine", 4.0, 3.6, 3.2, 0.42, 2.2, np.pi)
    for u, v, n in ((-4.0, 17.5, 16), (0.5, 15.6, 12), (4.5, 18.0, 12), (2.2, 7.5, 6), (-3.4, 7.4, 6)):
        s.luggage(u, v, n, int(10 * u + v) + 99)
    s.put(ambulance, 7.4, 14.0, 2.8)
    s.crates(-8.4, 11.5, 4)
    floodlight(s.m, -7.6, 5.0, 0.4)
    floodlight(s.m, 8.0, 9.4, -0.8)
    s.flat("papers", 0.0, 12.0, 3.6, 2.8)
    s.flat("blood", 2.6, 12.4, 1.8, 2.0)
    s.m.both("poster_evac", 0.0, 1.6, 13.0, 0.9, 1.2)
    s.m.post("RD_render", 0.0, 13.02, 0.0, 2.3, 0.1, TIMBER)
    return s


def riot():
    """The prison yard's ground (drive, ring road, pads, wear) and the old pen: ball court, fire, bus,
    watchtower. Everything else in the walls comes from `interiors/compound.py`."""
    s = Scene()
    m = s.m
    s.marks = []    # what the checks should see though it has no collider
    asphalt, lane, slab, dirt = tint(74, 74, 76), tint(84, 84, 82), tint(142, 138, 126), tint(116, 98, 74)
    paint, worn, oil = (1.0, 0.97, 0.85), tint(96, 82, 62), (0.07, 0.068, 0.066)

    def ground(u0, u1, v0, v1, y, colour, firm=True):
        """A flat field; `firm` keeps the grass off it."""
        m.quad("RD_render", [(u0, y, v1), (u1, y, v1), (u1, y, v0), (u0, y, v0)], colour)
        if firm:
            s.stop(u0, u1, v0, v1, -0.3, 0.03)

    def line(a, b, w=0.12, y=0.056, colour=paint):
        """A painted line, along u or v."""
        (u0, v0), (u1, v1) = a, b
        du, dv = (w / 2, 0.0) if u0 == u1 else (0.0, w / 2)
        ground(min(u0, u1) - du, max(u0, u1) + du, min(v0, v1) - dv, max(v0, v1) + dv, y, colour, False)

    # the frame is the yard's middle: the cell house stands at v = -48, the gate at v = +90
    # pads first, each layer at its own height: 0.030 earth, 0.034 concrete, 0.038 asphalt, wear above
    ground(-33.9, -6.0, -29.8, 33.8, 0.030, dirt)                      # the exercise yard
    for box in ((-18.0, 18.0, -41.4, -30.0), (-16.0, 16.0, -69.0, -54.6), (-62.0, -45.0, -3.0, 19.0), (48.0, 60.6, -10.0, 1.0), (60.6, 85.0, -16.0, 4.0),
                (52.0, 73.0, 59.7, 73.3), (62.0, 67.5, 16.0, 28.0), (20.0, 34.5, -56.0, -42.0), (-35.0, -20.0, -56.5, -46.0), (45.0, 67.0, -54.0, -46.0)):
        ground(*box, 0.034, slab)
    ground(-87.0, -43.0, 54.7, 73.3, 0.038, asphalt)                   # the car park and its way in
    ground(-43.0, -4.0, 60.4, 67.6, 0.038, asphalt)
    ground(4.0, 52.0, 64.4, 67.6, 0.036, lane)
    ground(-4.0, 4.0, -41.4, 96.0, 0.038, asphalt)                     # the drive
    for u in (-42.0, 42.0):                                            # the ring road
        ground(u - 3.0, u + 3.0, -75.0, 43.0, 0.040, asphalt)
    for u0, u1 in ((-39.0, -4.0), (4.0, 39.0)):
        ground(u0, u1, 37.0, 43.0, 0.040, asphalt)
    ground(-39.0, 39.0, -75.0, -69.0, 0.040, asphalt)
    # paint
    for v in np.arange(-26.0, 66.0, 6.0):
        line((0.0, v), (0.0, v + 2.6), 0.14)
    for u in (-3.7, 3.7):
        for v in (-28.0, -6.0, 18.0, 46.0):
            line((u, v), (u, v + 16.0), 0.1)
    for v in np.arange(-66.0, 34.0, 9.0):
        for u in (-42.0, 42.0):
            line((u, v), (u, v + 2.6))
    m.picture("arrow", 0.0, 0.058, 48.0, 1.8, 4.2, "+y")
    for v0, v1 in ((54.8, 60.3), (67.7, 73.2)):
        for k in range(16):
            line((-86.4 + 2.74 * k, v0), (-86.4 + 2.74 * k, v1), 0.1)
    # wear: patches, oil, drains, tyre marks, trodden ways
    rng = np.random.default_rng(12)
    for k, (u, v) in enumerate(((-1.6, 30.0), (2.0, 8.0), (-2.2, -14.0), (1.4, 57.0), (-42.6, -30.0), (42.8, 12.0), (41.2, -48.0), (-24.0, -72.4), (16.0, -71.8), (-20.0, 40.4), (28.0, 39.4), (-60.0, 64.4), (-75.0, 63.6))):
        s.patch(u, v, rng.uniform(1.6, 3.0), rng.uniform(1.8, 4.0), tint(52, 52, 54) if k % 3 else oil, 0.048)
    for u, v in ((-3.4, 36.4), (3.4, 12.0), (-3.4, -10.0), (-44.6, 8.0), (44.6, -20.0), (-10.0, -69.6), (20.0, 42.6), (-50.0, 61.0), (-57.0, 8.0)):
        m.quad("RD_render", [(u - 0.45, 0.052, v + 0.45), (u + 0.45, 0.052, v + 0.45), (u + 0.45, 0.052, v - 0.45), (u - 0.45, 0.052, v - 0.45)], oil)
        for a in (-0.3, -0.1, 0.1, 0.3):
            line((u + a, v - 0.4), (u + a, v + 0.4), 0.06, 0.057, METAL)
    def skid(points, w=0.26, gap=1.5):
        """Two tyre marks along a bend."""
        p = np.array(points, float)
        d = np.gradient(p, axis=0)
        n = np.c_[-d[:, 1], d[:, 0]] / np.hypot(*d.T)[:, None]
        for side in (-gap / 2, gap / 2):
            a, b = p + n * (side - w / 2), p + n * (side + w / 2)
            for k in range(len(p) - 1):
                m.quad("RD_render", [(a[k][0], 0.054, a[k][1]), (b[k][0], 0.054, b[k][1]), (b[k + 1][0], 0.054, b[k + 1][1]), (a[k + 1][0], 0.054, a[k + 1][1])][::-1], oil)
    skid(((0.6, 72.0), (0.2, 66.0), (-1.0, 60.0), (-1.4, 55.0)))
    skid(((1.6, 44.0), (2.0, 41.0), (4.5, 39.2), (9.0, 38.8), (14.0, 39.6)))
    skid(((-41.4, 30.0), (-41.8, 24.0), (-43.0, 18.0), (-42.6, 13.0)))
    skid(((-0.3, -69.0), (-0.3, -70.5), (-2.0, -72.6), (-7.0, -73.0)))
    for a, b, w in (((-45.0, -20.0), (-59.0, -21.5), 1.5), ((-45.0, -56.0), (-63.0, -58.0), 1.6), ((-34.0, 3.0), (-39.0, 3.0), 2.6), ((34.0, 3.0), (39.0, 3.0), 2.6), ((45.0, -29.5), (74.0, -29.0), 1.4),
                    ((10.4, 79.0), (10.0, 68.0), 1.5), ((46.0, 22.0), (62.0, 22.0), 1.8), ((-88.8, -13.0), (-75.0, -27.0), 1.2), ((-12.0, -44.0), (-20.0, -40.0), 1.4)):
        p, q = np.array(a), np.array(b)    # trodden ways
        d = (q - p) / np.linalg.norm(q - p)
        n, mid = np.array((-d[1], d[0])) * w / 2, (p + q) / 2 + rng.uniform(-0.4, 0.4, 2)
        for c, e in ((p, mid), (mid, q)):
            m.quad("RD_render", [(c[0] + n[0], 0.032, c[1] + n[1]), (e[0] + n[0], 0.032, e[1] + n[1]), (e[0] - n[0], 0.032, e[1] - n[1]), (c[0] - n[0], 0.032, c[1] - n[1])], worn)
    for u, v, w, d in ((16.0, -10.0, 17.0, 14.0), (17.0, 9.0, 15.0, 16.0), (17.0, 27.0, 14.0, 8.0), (20.0, 57.0, 16.0, 13.0), (63.0, -29.0, 21.0, 9.0), (-72.0, -27.0, 26.0, 20.0)):
        s.patch(u, v, w, d, worn, 0.031)                               # mud where the crowds stood
        s.stop(u - w * 0.38, u + w * 0.38, v - d * 0.38, v + d * 0.38, -0.3, 0.03)

    # the pen's fences, one corner torn down, and the yard's own between them
    for u in (-34.0, 34.0):
        s.fence((u, -30.0), (u, 0.0), 1.4)
        s.fence((u, 6.0), (u, 34.0), 1.4)
        s.fence((min(u, u * 0.35), 34.0), (max(u, u * 0.35), 34.0), 1.4)
    s.fence((-6.0, -29.0), (-6.0, -4.0), 1.4)
    s.fence((-6.0, 2.0), (-6.0, 30.0), 1.4)
    m.sheet("RD_decor", [(-34.0, 0.05, 6.0), (-31.6, 0.2, 5.0), (-31.8, 2.5, 4.4), (-34.0, 2.8, 6.0)], METAL)
    # the ball court: 15 by 28 m, hoops 3.05 up, the net of one torn away
    ground(-31.5, -14.5, -15.5, 14.5, 0.036, tint(98, 104, 98), False)
    for u in (-30.5, -15.5):
        line((u, -14.5), (u, 13.5))
    for v in (-14.5, -0.5, 13.5):
        line((-30.5, v), (-15.5, v))
    for t in np.arange(12) * np.pi / 6:
        a, b = np.array((np.cos(t), np.sin(t))), np.array((np.cos(t + np.pi / 6), np.sin(t + np.pi / 6)))
        p, q = [(-23.0 + c[0] * r, 0.056, -0.5 + c[1] * r) for r in (1.75, 1.87) for c in (a, b)][:2], [(-23.0 + c[0] * 1.87, 0.056, -0.5 + c[1] * 1.87) for c in (b, a)]
        m.quad("RD_render", [*p, *q][::-1], paint)
    for v, a in ((-14.5, 1), (13.5, -1)):
        for u in (-25.4, -20.6):
            line((u, v), (u, v + a * 5.8))
        line((-25.4, v + a * 5.8), (-20.6, v + a * 5.8))
        m.post("RD_render", -23.0, v - a * 1.2, 0.0, 3.3, 0.16, METAL)
        m.beam("RD_render", (-23.0, 3.2, v - a * 1.2), (-23.0, 3.3, v + a * 0.1), 0.12, METAL)
        m.box("RD_render", -23.9, 2.85, v + a * 0.1, -22.1, 3.95, v + a * 0.16, WHITE)
        line_ = [(-23.0 + 0.3 * np.cos(t), 3.05, v + a * 0.5 + 0.3 * np.sin(t)) for t in np.arange(8) * np.pi / 4]
        for p, q in zip(line_, line_[1:] + line_[:1]):
            m.beam("RD_render", p, q, 0.04, RED, 3)
        s.stop(-23.15, -22.85, v - a * 1.2 - 0.15, v - a * 1.2 + 0.15, -0.3, 3.3)
    m.drum("RD_render", -17.2, 5.2, 0.05, 0.27, 0.12, tint(150, 76, 40), 6, True, 0.06)    # the ball
    for v in (-8.0, 0.0, 8.0):    # benches along the court
        m.box("RD_render", -13.7, 0.4, v - 1.2, -13.2, 0.48, v + 1.2, TIMBER)
        for q in (-0.9, 0.9):
            m.box("RD_render", -13.65, 0.0, v + q - 0.1, -13.25, 0.4, v + q + 0.1, CONCRETE, "-y +y")
        s.stop(-13.7, -13.2, v - 1.2, v + 1.2, -0.3, 0.48)
    # the running line, round the yard inside the fence
    for u in (-33.0, -7.2):
        line((u, -26.8), (u, 30.8), 0.1, 0.050)
    for v in (-28.8, 32.8):
        line((-31.0, v), (-9.2, v), 0.1, 0.050)
    for a, b in (((-33.0, -26.8), (-31.0, -28.8)), ((-7.2, -26.8), (-9.2, -28.8)), ((-33.0, 30.8), (-31.0, 32.8)), ((-7.2, 30.8), (-9.2, 32.8))):
        m.beam("RD_render", (a[0], 0.02, a[1]), (b[0], 0.02, b[1]), 0.07, paint, 4)
    for k in range(3):    # the phones, one handset hanging
        v = -24.0 + 1.3 * k
        m.box("RD_render", -33.9, 1.0, v - 0.45, -33.4, 2.0, v + 0.45, BLUE, "+x")
        m.box("RD_render", -33.85, 1.15, v - 0.18, -33.6, 1.7, v + 0.18, DARK, "-x")
        m.beam("RD_render", (-33.55, 1.2, v), (-33.4, 0.4 if k == 1 else 1.05, v + 0.05), 0.03, METAL, 3)
    s.stop(-33.95, -33.4, -24.5, -20.9, -0.3, 2.0)
    s.flat("papers", -20.0, -21.0, 3.0, 2.2)
    s.flat("blood", -27.0, 3.0, 1.8, 2.2)
    s.marks += [(-21.5, -18.5, -22.0, -20.0, 0.0), (-28.0, -26.0, 2.0, 4.0, 0.0)]

    # the mattress fire, beside the drive
    s.patch(10.0, -26.0, 8.0, 6.0, ASH, 0.046)
    rng = np.random.default_rng(8)
    for k in range(9):
        with m.at(10.0 + rng.normal(0, 1.2), 0.05 + 0.13 * (k % 4), -26.0 + rng.normal(0, 0.9), rng.uniform(0, 3)):
            m.box("RD_render", -0.45, 0.0, -0.95, 0.45, 0.16, 0.95, SOOT if k < 6 else tint(120, 116, 98))
    s.stop(8.2, 11.8, -27.5, -24.5, -0.3, 0.6)
    s.solid += watchtower(m, 26.0, 21.0, 5.0)
    s.put(bus, 9.6, 53.4, 0.06, tint(112, 116, 112), DARK)
    s.put(police_car, -9.4, 54.0, 2.3)
    s.luggage(13.2, 56.5, 9, 3)    # they were told one bag each
    s.marks.append((12.2, 14.2, 55.5, 57.5, 0.0))
    board(m, "prison", 14.0, 93.0, 5.0, 0.64, 2.4)
    board(m, "evac", 13.6, 49.4, 3.0, 0.4, 2.0, 0.3)
    board(m, "block_a", -5.2, -30.2, 2.6, 0.34, 1.9)
    board(m, "chapel", -58.6, -51.2, 2.8, 0.36, 1.6, np.pi / 2)
    board(m, "triage", 8.4, 24.4, 2.8, 0.36, 1.8, -np.pi / 2)
    for k, (u, v) in enumerate(((3.0, -24.0), (5.4, -20.6), (-3.0, 20.0), (3.4, 46.0))):
        bag(m, u, v, k * 1.3, tint(120, 84, 58))
        s.flat("blood", u + 0.4, v + 0.3, 1.6, 1.8)
        s.marks.append((u - 0.5, u + 0.5, v - 0.5, v + 0.5, 0.0))
    # the wall itself gave a little on the east side: cracks and fallen blocks, no way through
    m.quad("RD_render", [(104.44, 0.2, 53.2), (104.44, 0.4, 48.6), (104.44, 3.4, 49.6), (104.44, 4.4, 52.0)], (0.2, 0.19, 0.18))
    for y, a, b in ((1.0, 49.0, 52.6), (2.0, 49.4, 52.2), (3.0, 50.0, 51.9)):
        m.beam("RD_render", (104.4, y, a), (104.4, y + 0.1, b), 0.04, RUST, 3)
    for k in range(14):
        a = rng.uniform(0.2, 0.55)
        with m.at(103.6 - abs(rng.normal(0, 0.9)), 0.0, 51.0 + rng.normal(0, 1.1), rng.uniform(0, 3)):
            m.box("RD_render", -a, 0.0, -a * 0.7, a, a * 1.1, a * 0.6, CONCRETE, "-y")
    s.stop(102.2, 104.5, 49.2, 52.8, -0.3, 0.6)
    return s


def mass_grave():
    """Outside Clinic South: a pit, a digger, the rows that were still waiting."""
    s = Scene()
    m = s.m
    dig, solids, _ = quarry_plant()
    for mat, (pos, _, uv, colour, _) in dig.parts.items():    # only the digger, not the crusher
        for p, t, c in zip(pos, uv, colour):
            if p[:, 0].max() < 3.0 and mat != "RD_signs":
                m.quad(mat, p + (-5.6, 0, -3.0), c[0, :3], t)
    s.stop(-7.3, -3.9, -5.2, -0.8, -0.3, 2.3)
    s.patch(1.8, 0.0, 9.0, 5.6, (0.07, 0.055, 0.045), 0.05)    # the pit, seen as a dark cut with spoil round it
    for u, v, r, h in ((-3.0, 3.2, 1.9, 0.9), (0.6, 4.2, 2.3, 1.2), (4.2, 4.0, 2.1, 1.0), (7.4, 1.6, 1.8, 0.8), (7.2, -2.0, 1.5, 0.7)):
        m.drum("RD_render", u, v, 0.0, h, r, EARTH, 8, False, 0.25)
        s.stop(u - r * 0.5, u + r * 0.5, v - r * 0.5, v + r * 0.5, -0.3, h * 0.7)
    for i in range(7):
        bag(m, -1.4 + 0.95 * i, -0.4 + 0.25 * (i % 3), 0.08 * (i % 3 - 1), high=0.4)
    for i in range(8):
        bag(m, -2.6 + 1.05 * i, -5.6, 0.05 * (i % 3 - 1), WHITE if i % 3 else DARK)
    for i in range(3):
        m.box("RD_render", 5.8 + 0.7 * i, 0.0, -4.4, 6.4 + 0.7 * i, 0.3, -3.6, WHITE, "-y")    # lime
    board(m, "danger", 0.0, -8.0, 3.0, 0.4, 1.6, np.pi)
    s.put(army_truck, -5.4, -9.6, 1.3)
    floodlight(m, 8.4, -5.0, -2.2)
    return s


def grounded():
    """Before the terminal: taxis, luggage and a queue for planes that did not come."""
    s = Scene()
    for u, a, c in ((-12.0, 1.5, YELLOW), (-5.4, 1.65, YELLOW), (9.6, 1.2, BLUE)):
        s.put(sedan, u, 13.6, a, c, doors=u > 0)
    s.put(bus, 1.8, 17.6, 1.6, WHITE, BLUE)
    for u, v, n in ((-2.8, 11.6, 14), (4.8, 11.8, 14), (0.0, 13.4, 9), (-9.0, 11.4, 6)):
        s.luggage(u, v, n, int(u * 3) + 99)
    for u in (-7.0, -4.8, 6.6, 8.8):
        trestle(s.m, u, 15.4, 0.04 * u)
        s.stop(u - 1.1, u + 1.1, 15.2, 15.6, -0.3, 0.95)
    board(s.m, "quarantine", 12.4, 15.6, 3.4, 0.44, 2.0)
    s.tent(14.0, 19.5, 0.2, colour=OLIVE, cross=True)
    s.flat("papers", 0.8, 11.8, 3.4, 2.6)
    s.flat("blood", -1.4, 14.4, 1.6, 1.8)
    return s


def camp():
    """A survivors' camp in Northwood: three tents in a ring, one torn, the pot still on the fire."""
    s = Scene()
    m = s.m
    s.tent(-4.6, -2.6, 0.9, (1.5, 2.0), colour=tint(92, 104, 88), high=1.9)
    s.tent(4.4, -3.0, -0.8, (1.5, 2.0), colour=tint(120, 88, 66), high=1.9)
    s.tent(0.2, -6.0, 0.0, (1.7, 2.2), colour=tint(80, 90, 108), high=2.0)
    for k in range(9):
        a = k * 2 * np.pi / 9
        m.box("RD_foundation", 0.75 * np.sin(a) - 0.15, 0.0, 0.75 * np.cos(a) - 0.15, 0.75 * np.sin(a) + 0.15, 0.22, 0.75 * np.cos(a) + 0.15, (1, 1, 1), "-y")
    s.patch(0, 0, 1.4, 1.4, ASH)
    for a in (0.3, 2.4, 4.5):
        m.beam("RD_render", (0.9 * np.sin(a), 0, 0.9 * np.cos(a)), (0, 1.35, 0), 0.05, TIMBER, 3)
    m.drum("RD_render", 0, 0, 0.55, 0.85, 0.2, DARK, 8)
    for u, v, a in ((-2.0, 1.4, 0.7), (1.9, 1.7, -0.6), (0.1, 2.5, 1.57)):
        m.beam("RD_render", (u - np.cos(a), 0.22, v + np.sin(a)), (u + np.cos(a), 0.22, v - np.sin(a)), 0.44, TIMBER, 6, True)
    m.beam("RD_render", (-6.0, 1.7, 3.0), (-1.6, 1.6, 4.6), 0.02, DARK, 3)
    for u, v in ((-6.0, 3.0), (-1.6, 4.6)):
        m.post("RD_render", u, v, 0.0, 1.8, 0.09, TIMBER)
    for k, c in enumerate((RED, WHITE, BLUE)):
        u, v = -5.2 + 1.2 * k, 3.3 + 0.43 * k
        m.sheet("RD_render", [(u, 0.8, v), (u + 0.6, 0.85, v + 0.22), (u + 0.6, 1.62, v + 0.2), (u, 1.66, v - 0.02)], c)
    s.crates(3.6, 2.2, 3, TIMBER, 6)
    s.drums((5.6, 1.0))
    s.luggage(-1.2, -2.6, 4, 5)
    s.flat("blood", 2.4, -0.8, 1.4, 1.8)
    s.flat("papers", -2.6, -0.4, 2.2, 1.6)
    return s


def crash():
    """The rescue helicopter, down beside its pad."""
    s = Scene()
    m = s.m
    hull = tint(168, 84, 58)
    with m.at(0, -0.25, 0, 0.6):
        tube(m, [(-2.2, 1.6, 0.35, 0.45), (-1.4, 1.4, 1.0, 1.1), (1.2, 1.3, 1.1, 1.15), (2.4, 1.1, 0.85, 0.8), (3.2, 0.9, 0.2, 0.25)], hull)
        tube(m, [(-6.8, 1.0, 0.16, 0.18), (-2.0, 1.6, 0.35, 0.42)], hull, 6)
        m.quad("RD_render", [(-0.85, 1.05, 2.5), (0.85, 1.05, 2.5), (0.8, 1.95, 1.75), (-0.8, 1.95, 1.75)], (0.05, 0.07, 0.085))
        for a, face in ((1.1, "+x"), (-1.1, "-x")):
            m.picture("dark", a * 1.0, 1.45, 0.4, 1.4, 1.2, face)
        m.drum("RD_render", 0, 0, 2.4, 2.95, 0.22, DARK, 6)
        for a, droop in ((0.4, -0.9), (2.6, -0.2), (4.2, -2.2)):    # the rotor, bent where it struck
            tip = np.array((4.6 * np.sin(a), 2.9 + droop, 4.6 * np.cos(a)))
            side = np.array((np.cos(a), 0, -np.sin(a))) * 0.17
            root = np.array((0.2 * np.sin(a), 2.9, 0.2 * np.cos(a)))
            m.sheet("RD_render", [root + side, root - side, tip - side, tip + side], DARK)
        for u in (-1.25, 1.25):
            m.beam("RD_render", (u, 0.32, -1.6), (u * 1.25, 0.32, 2.0), 0.1, METAL, 3)
    with m.at(-3.7, 0, -6.6, 1.1):
        m.sheet("RD_render", [(0, 0.1, 0.5), (0, 0.1, -0.7), (0, 1.9, -1.1), (0, 1.9, -0.4)], hull)
    s.turned([(-1.1, 1.1, -2.2, 2.6, -0.3, 2.3), (-0.3, 0.3, -6.8, -2.2, 0.3, 1.8)], 0, 0, 0.6)
    s.patch(0.6, -0.6, 7.0, 8.0, ASH, 0.05)
    for k in range(5):    # the furrow it ploughed
        m.drum("RD_render", 3.0 + 1.1 * k, 3.4 + 1.9 * k, 0.0, 0.3, 0.7, EARTH, 6, False, 0.0)
    s.crates(-4.6, 1.8, 2, WHITE, 7)
    m.picture("cross_red", -4.6, 0.62, 1.8, 0.45, 0.45, "+y")
    s.flat("blood", 2.0, 3.0, 1.4, 1.6)
    s.flat("papers", -2.6, 3.6, 3.0, 2.2)
    return s


def sealed():
    """The tunnel's west mouth: somebody tried to close the road. The road runs along v, the tunnel at +v."""
    s = Scene()
    with s.m.at(-2.6, 0, 0, 0):
        container(s.m, 0, 0, 0.0, RED, turned=True)
    s.stop(-5.6, 0.4, -1.2, 1.2, -0.3, 2.55)
    s.m.picture("turn", -2.6, 1.6, -1.24, 4.4, 0.56, "-z")
    s.m.picture("tag_hear", -2.6, 0.75, -1.25, 4.4, 1.0, "-z")
    s.jersey(4.8, -0.6, 0.1)
    s.put(sedan, 2.2, -8.0, 0.1, WHITE, doors=True)
    s.put(sedan, -2.0, -11.0, 0.0, GREEN, doors=True)
    s.put(sedan, -1.8, -17.4, -0.06, BLUE)
    s.luggage(0.4, -6.0, 6, 9)
    s.drums((1.3, 1.4))
    s.flat("papers", 1.4, -13.4, 3.0, 2.2)
    s.flat("blood", 2.2, 3.4, 1.8, 2.2)
    return s


def barricade():
    """City A's main street: neighbours walled it off with a bus and their furniture."""
    s = Scene()
    m = s.m
    s.put(bus, -1.5, 0.0, np.pi / 2 - 0.12, tint(132, 60, 48), WHITE)
    rng = np.random.default_rng(12)
    for k in range(10):    # wardrobes, tables, sofas on the far side of the gap
        u, v = 5.7 + rng.uniform(-0.5, 0.6), rng.uniform(-1.0, 1.0)
        with m.at(u, 0.55 * (k // 4), v, rng.uniform(-0.5, 0.5)):
            w, h, d = rng.uniform(0.4, 0.85), rng.uniform(0.4, 0.9), rng.uniform(0.25, 0.45)
            m.box("RD_render", -w, 0.0, -d, w, h, d, (TIMBER, tint(96, 72, 58), tint(88, 96, 88), RUST)[rng.integers(4)], "-y")
    s.stop(5.0, 6.5, -1.2, 1.2, -0.3, 1.7)
    s.bags((-3.2, 3.0), (0.0, 3.0), 3, 9)
    s.drums((2.4, 2.9))
    s.flat("blood", 3.6, -1.6, 1.8, 2.2)
    s.flat("papers", 1.0, -4.6, 3.4, 2.6)
    for k in range(3):
        bag(m, 1.2 + 1.0 * k, -7.2 + 0.3 * k, 1.2 + 0.3 * k, tint(96, 90, 76))
    return s


def fuel_queue():
    """Cars queued for a pump that ran dry; one driver would not wait. The road runs along v."""
    s = Scene()
    for k, (u, c) in enumerate(((2.3, BLUE), (2.1, RUST), (2.4, WHITE), (2.2, GREEN), (2.0, SAND))):
        s.put(sedan, u, -6.4 * k, 0.03 * (-1) ** k, c, doors=k in (1, 3))
    s.put(sedan, -0.4, 4.6, 0.8, SOOT, burnt=True)
    s.patch(-0.4, 4.6, 5.0, 5.0, ASH)
    for k in range(5):
        s.m.box("RD_render", 4.2 + 0.3 * (k % 2), 0.0, -2.0 - 2.7 * k, 4.5 + 0.3 * (k % 2), 0.38, -1.8 - 2.7 * k, RED, "-y")    # empty cans
    s.flat("papers", 0.0, -9.0, 2.8, 2.0)
    s.flat("blood", 0.6, 1.2, 1.4, 1.8)
    return s


# --- setting them down --------------------------------------------------------------------------

class Ground(Island):
    """The island with its road surface: what a scene stands on."""

    def __init__(self):
        super().__init__()
        roads = Glb(KIT.parent / "map_roads.glb")
        at, along = [], []
        for node in roads.doc["nodes"]:
            if node["name"].startswith(("road_", "pier_road", "airport_road", "resort_road")):
                for prim in roads.doc["meshes"][node["mesh"]]["primitives"]:
                    pos = roads.primitive_arrays(prim)[0]["POSITION"]
                    at.append(pos)
                    along.append(np.full(len(pos), node["name"].startswith("road_hw")))
        self.road_at, self.highway = np.concatenate(at), np.concatenate(along)
        self.near_road = cKDTree(self.road_at[:, (0, 2)])

    def surface(self, x, z):
        """Height a wheel stands at: the road where there is one, else the land."""
        land = self.ground(x, z)
        d, k = self.near_road.query(np.c_[np.ravel(x), np.ravel(z)], 3)
        w = 1 / np.maximum(d, 0.05)
        road = ((self.road_at[k, 1] * w).sum(1) / w.sum(1)).reshape(np.shape(land))
        return np.where(d[:, 0].reshape(np.shape(land)) < 2.5, np.maximum(road, land), land)

    def road_spot(self, place, ok=lambda x, z: True, straight=26.0):
        """(x, z, yaw) on the highway nearest `place` where it runs straight; +v along it, away from `place`."""
        hw = self.road_at[self.highway][:, (0, 2)]
        tree = cKDTree(hw)
        for k in np.argsort(np.hypot(*(hw - place).T))[::7]:
            p = hw[k]
            near = hw[tree.query_ball_point(p, straight)]
            mid = near.mean(0)
            _, spread, axes = np.linalg.svd(near - mid, full_matrices=False)
            side = np.abs((near - mid) @ axes[1]).max()
            if side < 6.5 and np.hypot(*(mid - p)) < 6 and ok(*mid):
                d = axes[0] * (1 if axes[0] @ (mid - place) >= 0 else -1)
                return float(mid[0]), float(mid[1]), float(np.arctan2(d[0], d[1]))
        raise SystemExit(f"no straight road near {np.round(place)}")

    def scene(self, name, s, x, z, yaw, clear=None, flat=None):
        """Drapes a scene over the surface and adds it and its colliders. `clear` is the (u0, u1, v0, v1)
        whose loose things go first; `flat` a fixed height instead (a pier's deck)."""
        if clear:
            self.clear(corners(x, z, yaw, clear), "PDFTC")
        base = float(self.surface(np.array([x]), np.array([z]))[0]) if flat is None else flat
        rise = (lambda u, v: np.zeros(np.shape(u))) if flat is not None else (lambda u, v: self.surface(*to_world(x, z, yaw, u, v)) - base)
        for pos, *_ in s.m.parts.values():
            for p in pos:
                p[:, 1] += rise(p[:, 0], p[:, 2])
        s.m.write(self.kit, name)
        self.rows.append(["B", name, f"{x:.3f}", f"{base:.3f}", f"{z:.3f}", f"{yaw:.4f}", "1.000", "1.000", "1.000"])
        for b in s.solid:
            if len(b) == 6:
                b = (0.0, 0.0, 0.0, *b)
            u, v, turn, u0, u1, v0, v1, low, top = b
            c, d = np.cos(turn), np.sin(turn)
            mu, mv = (u0 + u1) / 2, (v0 + v1) / 2
            cu, cv = u + mu * c + mv * d, v - mu * d + mv * c
            wx, wz = to_world(x, z, yaw, cu, cv)
            y = base + float(rise(np.array([cu]), np.array([cv]))[0])
            self.solids.append(solid_row((float(wx), y, float(wz), yaw + turn), -(u1 - u0) / 2, (u1 - u0) / 2, -(v1 - v0) / 2, (v1 - v0) / 2, low, top))
        print(f"{name} at {x:.0f},{z:.0f}: {s.m.triangles()} triangles, {len(s.solid)} colliders")


def main():
    island = Ground()
    if any(r[1].startswith("Sc_") for r in island.rows[1:]):
        raise SystemExit("scenes already placed; run the chain from rework_map.py first")
    pixel = lambda p: np.asarray(concept.world(p), float)
    town = lambda name: pixel(PLACES[name][0])

    def stand(kind, near=None):
        """The frame of the building `kind` nearest `near`."""
        spots = [tuple(float(v) for v in r[2:6]) for r in island.rows[1:] if r[1] == kind]
        x, y, z, yaw = min(spots, key=lambda s: 0 if near is None else np.hypot(s[0] - near[0], s[2] - near[1]))
        return x, y, z, yaw

    # before the services' doors
    for name, make, kind, near, area in (("Sc_triage", triage, "Svc_hospital", None, (-8.4, 8.4, 5.2, 15.0)),
                                         ("Sc_last_stand", last_stand, "Svc_police", town("City A"), (-6.5, 7.5, 4.3, 12.2)),
                                         ("Sc_overrun", overrun, "Svc_police", town("City B"), (-7.5, 6.5, 4.3, 13.0)),
                                         ("Sc_engine", engine_out, "Svc_fire", None, (-6.8, 6.8, 5.2, 12.4)),
                                         ("Sc_grounded", grounded, "Lm_terminal", None, (-15.5, 17.0, 11.0, 23.0))):
        x, y, z, yaw = stand(kind, near)
        island.scene(name, make(), x, z, yaw, area)
    x, y, z, yaw = stand("Lm_pier")
    island.scene("Sc_last_boat", last_boat(), x, z, yaw, flat=y)

    # on the roads
    over_water = lambda x, z: float(island.ground(x, z)) < -0.6
    dry = lambda x, z: float(island.ground(x, z)) > 1.5
    yards = [corners(float(r[2]), float(r[4]), float(r[5]), island.extent(r[1])) for r in island.rows[1:] if r[1].startswith("Svc_")]
    clear_of = lambda gap: (lambda x, z: dry(x, z) and np.hypot(*(island.built - (x, z)).T).min() > gap and min(box_distance(q, x, z) for q in yards) > gap / 2)
    for name, make, place, ok, area in (
            ("Sc_checkpoint", checkpoint, pixel((250, 584)), clear_of(26), (-12.0, 12.0, -18.0, 21.5)),
            ("Sc_bridge", bridge, pixel((388, 632)), over_water, (-4.2, 4.2, -19.0, 8.0)),
            ("Sc_pile_up", pile_up, pixel((640, 503)), clear_of(20), (-6.0, 6.5, -14.0, 9.0)),
            ("Sc_fuel_queue", fuel_queue, np.array(stand("Svc_fuel", (-7.6, -489.9)))[[0, 2]], clear_of(9), (-3.6, 5.0, -29.0, 8.0))):
        x, z, yaw = island.road_spot(place, ok)
        island.scene(name, make(), x, z, yaw, area)
    mouth = pixel((concept.TUNNEL_WEST, concept.TUNNEL_Y))    # the road climbs to it from the west
    x, z, yaw = island.road_spot(mouth, lambda x, z: x < mouth[0] - 16, 14.0)
    island.scene("Sc_sealed", sealed(), x, z, yaw + np.pi, (-6.0, 6.0, -20.0, 5.0))
    # City A's main street, near its middle: where it runs straight and no door opens within reach
    streets = island.road_at[~island.highway][:, (0, 2)]
    tree, ways_in = cKDTree(streets), np.array([(float(r[1]), float(r[2]), float(r[3]), float(r[4]), float(r[5])) for r in read_csv(ROUTES)[1:]])
    doors = cKDTree(np.c_[to_world(ways_in[:, 0], ways_in[:, 1], ways_in[:, 2], ways_in[:, 3], ways_in[:, 4])])
    for p in streets[np.hypot(*(streets - town("City A")).T).argsort()[::5]]:
        near = streets[tree.query_ball_point(p, 14.0)]
        mid = near.mean(0)
        d = np.linalg.svd(near - mid, full_matrices=False)[2][0]
        across = np.abs((near - mid) @ (-d[1], d[0])).max()
        spots = mid + np.outer(np.linspace(-6.0, 6.0, 7), (-d[1], d[0]))
        if across < 4.6 and np.hypot(*(mid - p)) < 2 and doors.query(spots)[0].min() > 4.4:
            break
    else:
        raise SystemExit("no place for the barricade")
    island.scene("Sc_barricade", barricade(), *map(float, mid), float(np.arctan2(d[0], d[1])), (-7.0, 7.0, -8.5, 4.0))

    # on open ground
    farms = [r for r in island.rows[1:] if r[1] == FARMHOUSE]
    rect = (-16.5, 13.5, -14.5, 17.0)
    def room(r):
        """How clear and level the ground round a farmhouse is, and how near West Farms."""
        x, z, yaw = float(r[2]), float(r[4]), float(r[5])
        gu, gv = (a.ravel() for a in np.meshgrid(np.arange(rect[0], rect[1], 2.0), np.arange(rect[2], rect[3], 2.0)))
        wx, wz = to_world(x, z, yaw, gu, gv)
        g = island.ground(wx, wz)
        u, v = to_local(x, z, yaw, island.built[:, 0], island.built[:, 1])
        others = ((u > rect[0] - 6) & (u < rect[1] + 6) & (v > rect[2] - 6) & (v < rect[3] + 6)).sum() - 1
        return 40.0 * others + 200.0 * island.road(wx, wz).any() + 12.0 * np.ptp(g) + 100.0 * (g.min() < 0.8) + 0.01 * np.hypot(*(town("West Farms") - (x, z)))
    best = min(farms, key=room)
    x, z, yaw = float(best[2]), float(best[4]), float(best[5])
    s = farm()
    for q in [r for r in island.rows[1:] if r[0] in "PDFT" and np.hypot(float(r[2]) - x, float(r[4]) - z) < 24]:
        u, v = to_local(x, z, yaw, float(q[2]), float(q[4]))
        if rect[0] < u < rect[1] and rect[2] < v < rect[3] and not (-10.6 < u < 6.8 and -6.1 < v < 7.6):
            island.clear(corners(float(q[2]), float(q[4]), 0.0, (-0.05, 0.05, -0.05, 0.05)))
    island.scene("Sc_farm", s, x, z, yaw)

    centre = np.asarray(concept.world(PRISON[0]), float)
    island.scene("Sc_riot", riot(), *map(float, centre), 0.0)
    for name, make, place, rect, how in (("Sc_grave", mass_grave, town("Clinic South"), (-9.0, 10.0, -12.0, 7.5), dict(rough=1.2)),
                                         ("Sc_camp", camp, pixel((250, 415)), (-8.0, 8.0, -9.5, 6.5), dict(rough=1.3)),
                                         ("Sc_crash", crash, pixel(HELIPAD) + (0.0, 34.0), (-8.0, 10.0, -9.0, 13.0), dict(rough=1.2))):
        x, y, z, yaw = island.plot(place, rect, **how)
        island.clear(corners(x, z, yaw, rect), "PDFT")
        island.scene(name, make(), x, z, yaw)

    save_instances(island.rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    compact(island.kit)
    island.kit.save(KIT)
    assert sum(r[1].startswith("Sc_") for r in island.rows[1:]) == 17, "a scene is missing"


if __name__ == "__main__":
    main()
