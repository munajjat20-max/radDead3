#!/usr/bin/env python3
"""The island's first services: one hospital, three clinics, two police stations, a fire station and
fuel stations, built with the block generator of `add_blocks.py` and set on a flat road-side
plot near each place of the concept map. `add_civic.py` adds the other public buildings.

    python tools/add_services.py

Run after add_blocks.py and before make_trees.py and map_windows.py. Whatever stood on a plot
(houses with their rooms, cars, props, trees, colliders) is taken away.
"""
import cv2
import numpy as np

import concept
from add_blocks import HALF, WOOD, model, save_instances
from fix_buildings import (INSTANCES, INTERIORS, KIT, ROUTES, SOLIDS, TERRAIN, read_csv, solid_row,
                           to_world, write_csv)
from glb_edit import Glb, compact
from grow_island import CELL, GRID, SPAWN, corners, kit_bounds, overlap, sampler
from rework_map import PLACES, reserved_quads
from world_kit import DARK, GROUND, METAL, TRIM, Model, roof_plant, tint

ROADS = TERRAIN.parent / "models" / "map" / "map_roads.glb"

PALE, TEAL, OLIVE = tint(206, 205, 194), tint(58, 92, 92), tint(74, 80, 56)
NAVY, FIRE_RED, ORANGE, CREAM = tint(40, 52, 78), tint(116, 42, 34), tint(176, 112, 48), tint(184, 176, 152)
YARD, KERB, PAINT = (0.3, 0.3, 0.29), (0.5, 0.49, 0.46), (0.75, 0.73, 0.66)


def yard(m, half, v0, v1):
    """A paved forecourt with a kerb along its sides."""
    m.quad("RD_foundation", [(-half, 0.03, v1), (half, 0.03, v1), (half, 0.03, v0), (-half, 0.03, v0)], (1.4, 1.4, 1.35))
    for u in (-half, half - 0.15):
        m.box("RD_render", u, 0.0, v0, u + 0.15, 0.13, v1, KERB, "-y")


def lines(m, us, v0, v1):
    for u in us:
        m.quad("RD_render", [(u - 0.06, 0.045, v1), (u + 0.06, 0.045, v1), (u + 0.06, 0.045, v0), (u - 0.06, 0.045, v0)], PAINT)


def porch(m, half, v0, v1, y, colour, thick=0.35, post=0.22, edge=None):
    """A flat roof on four posts, a light edge round it. Returns the posts' boxes."""
    m.box("RD_render", -half, y, v0, half, y + thick, v1, colour, "-z")
    m.box("RD_render", -half - 0.05, y + thick, v0, half + 0.05, y + thick + 0.07, v1 + 0.05, edge or TRIM, "-z")
    posts = [(u, 0.0, v, u + post, y, v + post) for u in (-half + 0.2, half - 0.2 - post) for v in (v0 + 0.2, v1 - 0.2 - post)]
    m.boxes("RD_render", posts, METAL, "-y +y")
    for u0, _, w0, u1, _, w1 in posts if post > 0.2 else ():    # a footing against cars
        m.box("RD_render", u0 - 0.08, 0.0, w0 - 0.08, u1 + 0.08, 0.7, w1 + 0.08, KERB, "-y")
    return posts


def post_solids(boxes):
    return [(b[0], b[3], b[2], b[5], -0.3, b[4]) for b in boxes]


def graft(m, k, u=0.0, v=0.0):
    """Adds the faces of the model `k` to `m`, moved to (u, v)."""
    with m.at(u, 0, v):
        for mat, (pos, _, uv, tones, _) in k.parts.items():
            for p, t, c in zip(pos, uv, tones):
                m.quad(mat, p, c[0, :3] / (0.6 + 0.4 * np.clip(p[0, 1] / 1.2, 0, 1)), t)


class Room:
    """Furniture of a building: its own model, drawn only near, with a collider under each thing."""

    def __init__(self):
        self.m, self.solid = Model(ground=False), []

    def stop(self, u0, u1, v0, v1, base, top):
        self.solid.append((u0, u1, v0, v1, base, top))

    def counter(self, u0, v0, u1, v1, y, colour, h=1.05):
        self.m.box("RD_render", u0, y, v0, u1, y + h, v1, colour, "-y")
        self.m.box("RD_render", u0 - 0.06, y + h, v0 - 0.06, u1 + 0.06, y + h + 0.05, v1 + 0.06, WOOD, "-y")
        self.stop(u0, u1, v0, v1, y, y + h)

    def bed(self, u, v, y, sheet=(0.85, 0.84, 0.78), bloody=False):
        """A bed 0.9 by 2, its head at -v."""
        m = self.m
        for a in (-0.4, 0.4):
            for b in (-0.9, 0.9):
                m.post("RD_render", u + a, v + b, y, y + 0.45, 0.05, METAL)
        m.box("RD_render", u - 0.45, y + 0.45, v - 1.0, u + 0.45, y + 0.62, v + 1.0, sheet)
        m.box("RD_render", u - 0.32, y + 0.62, v - 0.95, u + 0.32, y + 0.72, v - 0.55, (1.0, 1.0, 0.95), "-y")
        m.box("RD_render", u - 0.45, y + 0.45, v - 1.05, u + 0.45, y + 1.0, v - 1.0, METAL, "-y")
        if bloody:
            m.picture("blood", u, y + 0.63, v + 0.2, 0.8, 0.9, "+y")
        self.stop(u - 0.45, u + 0.45, v - 1.0, v + 1.0, y, y + 0.62)

    def drip(self, u, v, y):
        self.m.post("RD_render", u, v, y, y + 1.8, 0.04, METAL)
        self.m.box("RD_render", u - 0.08, y + 1.45, v - 0.03, u + 0.08, y + 1.75, v + 0.03, (0.8, 0.82, 0.7))

    def screen(self, u, v0, v1, y, colour=(0.35, 0.5, 0.48)):
        """A curtain on a rail between beds."""
        self.m.sheet("RD_render", [(u, y + 0.3, v0), (u, y + 0.3, v1), (u, y + 2.0, v1), (u, y + 2.0, v0)], colour)

    def shelf(self, u0, v0, u1, v1, y, facing, h=1.9):
        """A rack with what the looters left, its goods on the `facing` side."""
        self.m.box("RD_render", u0, y, v0, u1, y + h, v1, (0.3, 0.29, 0.27), "-y")
        u, v = (u0 + u1) / 2, (v0 + v1) / 2
        at = {"+z": (u, v1 + 0.02, u1 - u0), "-z": (u, v0 - 0.02, u1 - u0), "+x": (u1 + 0.02, v, v1 - v0), "-x": (u0 - 0.02, v, v1 - v0)}[facing]
        self.m.picture("goods", at[0], y + h / 2, at[1], at[2], h, facing)
        self.stop(u0, u1, v0, v1, y, y + h)

    def lockers(self, u0, u1, v, y, colour):
        self.m.box("RD_render", u0, y, v, u1, y + 1.9, v + 0.5, colour, "-y")
        n = int(round((u1 - u0) / 0.5))
        for k in range(n):
            self.m.box("RD_render", u0 + k * 0.5 + 0.03, y + 0.1, v + 0.5, u0 + k * 0.5 + 0.47, y + 1.8, v + 0.53, [c * 0.75 for c in colour], "-z")
        self.stop(u0, u1, v, v + 0.5, y, y + 1.9)

    def bars(self, a, b, y, along="x"):
        """The front of a cell from `a` to `b` (u or v), at a fixed v or u: `along` is (axis, where)."""
        axis, where = along
        at = (lambda t: (t, where)) if axis == "x" else (lambda t: (where, t))
        for t in np.arange(a, b + 0.01, 0.15):
            self.m.post("RD_render", *at(t), y, y + 2.4, 0.035, DARK)
        for h in (0.1, 1.2, 2.4):
            p, q = at(a), at(b)
            self.m.beam("RD_render", (p[0], y + h, p[1]), (q[0], y + h, q[1]), 0.05, DARK)
        p, q = at(a), at(b)
        self.stop(p[0] - 0.05, q[0] + 0.05, p[1] - 0.05, q[1] + 0.05, y, y + 2.4)

    def litter(self, u, v, y, what="papers", w=2.0, h=1.5):
        self.m.picture(what, u, y + 0.012, v, w, h, "+y")


def hospital():
    front = [(u, 1.9, 0.75, 2.45, k) for u, k in ((-6.4, "boards"), (-3.9, "dark"), (3.9, "glass"), (6.4, "boards"))]
    m, solid, route, top = model(3, 8.0, 5.0, door=(-1.2, 1.2), door_top=2.5, furnished=False, colour=PALE, trim=tint(150, 156, 148),
                                 base=TEAL, window=(1.7, 0.85, 2.35), spacing=2.5, margin=1.5, seed=7, boarded=0.12, broken=0.25, front=front)
    yard(m, 8.0, 5.0, 14.5)
    posts = porch(m, 3.0, 5.0, 8.5, 3.0, FIRE_RED, 0.55, 0.28, PALE)
    m.picture("emergency", 0.0, 3.28, 8.51, 3.6, 0.45)
    for face, u in (("+x", 3.01), ("-x", -3.01)):
        m.picture("emergency", u, 3.28, 6.8, 3.0, 0.4, face)
    m.box("RD_render", -8.1, 0.0, 5.0, -7.45, top + 2.6, 5.5, TEAL, "-y")    # the fin with the cross, seen down the street
    m.box("RD_render", -8.35, top + 0.2, 5.02, -6.55, top + 2.0, 5.56, PALE)
    m.picture("cross_red", -7.45, top + 1.1, 5.57, 1.6, 1.6)
    m.picture("cross_red", -8.36, top + 1.1, 5.29, 0.5, 1.6, "-x")
    m.picture("hospital", 1.6, 9.45, 5.09, 9.6, 0.62)
    m.picture("arrow", 0.0, 0.05, 11.6, 1.0, 2.4, "+y")
    lines(m, (-7.0, -4.2, 4.2, 7.0), 8.8, 13.6)
    m.picture("blood", 0.4, 0.05, 9.2, 1.6, 1.8, "+y")
    m.picture("papers", -2.4, 0.05, 9.8, 3.0, 2.2, "+y")
    m.picture("poster_strain", -1.75, 1.6, 5.08, 0.5, 0.7)
    m.picture("tag_dead", 5.1, 0.72, 5.07, 3.2, 0.8)
    roof_plant(m, 8.0, 5.0, 9.06, 3)
    m.box("RD_render", 0.4, top + 0.35, -3.4, 7.0, top + 0.6, 3.2, (0.34, 0.34, 0.33))    # the roof pad on its legs
    m.picture("helipad", 3.7, top + 0.62, -0.1, 5.6, 5.6, "+y")
    for u in (0.7, 3.7, 6.7):
        for v in (-3.1, 2.9):
            m.post("RD_render", u, v, 9.06, top + 0.35, 0.22, METAL)
    r = Room()
    r.counter(2.4, 0.4, 5.4, 1.1, GROUND, TEAL)
    r.shelf(7.2, -1.6, 7.7, 1.4, GROUND, "-x")
    for u in (4.0, 6.0):
        r.bed(u, -2.6, GROUND, bloody=u == 4.0)
        r.drip(u + 0.7, -3.2, GROUND)
    for u in (-6.6, -5.9, -5.2):    # the waiting row
        r.m.box("RD_render", u - 0.28, GROUND + 0.4, 3.9, u + 0.28, GROUND + 0.48, 4.4, TEAL)
        r.m.box("RD_render", u - 0.28, GROUND + 0.48, 4.36, u + 0.28, GROUND + 0.95, 4.42, TEAL)
        r.m.post("RD_render", u, 4.15, GROUND, GROUND + 0.4, 0.08, DARK)
    r.stop(-6.9, -4.9, 3.9, 4.42, GROUND, GROUND + 0.9)
    r.litter(1.0, 2.6, GROUND)
    r.litter(1.4, -1.4, GROUND, "blood", 1.4, 1.6)
    for k in (1, 2):    # the wards: beds in two rows with curtains between
        f = GROUND + 3.0 * k
        for i, u in enumerate((0.2, 2.6, 5.0, 7.0)):
            r.bed(u, 3.4 if i % 2 else 3.5, f, bloody=(i + k) % 3 == 0)
            if i < 3:
                r.screen(u + 1.2, 2.3, 4.6, f)
                r.drip(u + 0.75, 4.3, f)
        r.shelf(7.2, -2.6, 7.7, 0.6, f, "-x")
        r.litter(3.0, 0.4, f, "blood" if k == 1 else "papers", 1.6, 1.4)
    return m, solid + post_solids(posts) + [(-8.1, -7.45, 5.0, 5.5, -0.3, 12.0)], route, (-8.5, 8.5, -5.5, 15.0), r


def clinic():
    front = [(-3.3, 2.0, 0.8, 2.35, "boards"), (3.3, 2.0, 0.8, 2.35, "glass")]
    m, solid, route, top = model(1, 5.0, 4.0, furnished=False, colour=tint(198, 204, 192), trim=tint(134, 150, 138), base=tint(40, 96, 66),
                                 window=(1.5, 0.95, 2.3), seed=21, front=front, boarded=0.1, broken=0.3, parapet=0.9)
    yard(m, 5.0, 4.0, 7.5)
    posts = porch(m, 1.7, 4.0, 5.9, 2.55, tint(40, 96, 66), 0.28, 0.16)
    m.picture("clinic", 0.0, 3.42, 4.08, 5.6, 0.62)
    m.box("RD_render", 3.5, 0.0, 6.6, 3.68, 3.2, 6.78, METAL, "-y")    # the roadside cross
    m.box("RD_render", 2.95, 3.2, 6.6, 4.25, 4.5, 6.78, PALE)
    m.picture("cross_green", 3.6, 3.85, 6.79, 1.2, 1.2)
    m.picture("cross_green", 3.6, 3.85, 6.59, 1.2, 1.2, "-z")
    for v in (4.4, 6.4):    # a ramp rail
        m.post("RD_render", -1.9, v, 0.0, 0.95, 0.06, METAL)
    m.beam("RD_render", (-1.9, 0.95, 4.4), (-1.9, 0.95, 6.4), 0.06, METAL)
    m.picture("poster_strain", -0.95, 1.55, 4.08, 0.5, 0.7)
    m.picture("poster_missing", 1.0, 1.5, 4.08, 0.45, 0.62)
    m.picture("papers", 0.9, 0.05, 6.2, 2.6, 2.0, "+y")
    m.box("RD_render", 1.4, 3.06, -2.6, 3.0, 3.9, -1.2, METAL, "-y")
    m.picture("vent", 2.2, 3.91, -1.9, 1.1, 1.1, "+y")
    m.post("RD_render", -3.6, -2.4, 3.06, 5.6, 0.06, DARK)
    r = Room()
    r.counter(1.6, 0.2, 4.0, 0.8, GROUND, tint(70, 110, 90))
    r.bed(3.9, -2.4, GROUND, bloody=True)
    r.drip(3.2, -3.0, GROUND)
    r.screen(2.9, -3.6, -1.4, GROUND)
    r.shelf(-4.7, -3.7, -2.0, -3.25, GROUND, "+z")
    r.shelf(-0.6, -3.7, 2.2, -3.25, GROUND, "+z")
    r.litter(0.6, -1.2, GROUND)
    r.litter(2.2, -1.9, GROUND, "blood", 1.2, 1.2)
    return m, solid + post_solids(posts) + [(3.4, 3.8, 6.5, 6.9, -0.3, 4.5)], route, (-5.5, 5.5, -4.5, 8.0), r


def police():
    front = [(-3.2, 1.3, 1.1, 2.3, "boards"), (2.95, 2.9, 0.0, 2.5, "shutter")]
    m, solid, route, top = model(2, 5.0, 4.0, furnished=False, wall="RD_brick", colour=(0.72, 0.72, 0.74), trim=tint(140, 142, 138), base=NAVY,
                                 window=(1.0, 1.1, 2.3), spacing=2.2, seed=33, front=front, boarded=0.35, broken=0.15)
    yard(m, 5.0, 4.0, 7.5)
    m.box("RD_render", -5.0, 2.72, 4.0, 5.0, 3.42, 4.18, NAVY, "-z")
    m.picture("police", -1.1, 3.07, 4.19, 5.0, 0.6)
    m.picture("star", 2.6, 3.07, 4.19, 0.62, 0.62)
    m.box("RD_render", -1.05, 2.55, 4.0, 1.05, 2.68, 5.1, NAVY, "-z")    # a flat hood on two stays
    for u in (-0.95, 0.95):
        m.beam("RD_render", (u, 2.66, 5.0), (u, 3.5, 4.1), 0.05, DARK)
        m.box("RD_render", u - 0.14, 1.9, 4.06, u + 0.14, 2.3, 4.32, tint(60, 96, 168), "-z")    # the blue lamps
    for u, w in ((-3.2, 1.3),):    # bars before the ground floor window
        for a in np.linspace(u - w / 2, u + w / 2, 6):
            m.post("RD_render", a, 4.05, 1.1, 2.36, 0.04, DARK)
    m.picture("tag_hear", -3.0, 0.72, 4.07, 2.4, 0.6)
    m.picture("poster_zone", 1.05, 1.45, 4.08, 0.45, 0.62)
    m.picture("hand", -0.9, 1.3, 4.09, 0.24, 0.32)
    roof_plant(m, 5.0, 4.0, 6.06, 5, tank=False)
    for k in range(5):    # the radio mast, a lattice of three legs
        y, w = 6.06 + k * 1.5, 0.42 - k * 0.07
        legs = [(3.6 + w * np.sin(a), -2.4 + w * np.cos(a)) for a in np.arange(3) * 2.0944]
        for (a, b), (c, d) in zip(legs, legs[1:] + legs[:1]):
            m.beam("RD_render", (a, y, b), (a * 0.9 + 0.36, y + 1.5, b * 0.9 - 0.24), 0.05, FIRE_RED if k % 2 else PALE)
            m.beam("RD_render", (a, y, b), (c, y + 0.75, d), 0.03, METAL)
    m.post("RD_render", -4.6, 7.1, 0.0, 6.2, 0.08, METAL)    # the flag pole, its flag in rags
    m.sheet("RD_render", [(-4.55, 5.3, 7.1), (-3.5, 5.2, 7.2), (-3.35, 5.9, 7.1), (-4.55, 6.1, 7.1)], tint(66, 92, 140))
    r = Room()
    r.counter(1.6, -0.4, 4.0, 0.2, GROUND, NAVY)
    r.lockers(1.0, 4.5, -3.75, GROUND, tint(70, 80, 88))
    r.bars(1.6, 4.7, GROUND + 3.0, ("x", 0.6))    # upstairs, the cell
    r.bars(0.7, 3.7, GROUND + 3.0, ("z", 1.6))
    r.bed(4.2, 2.4, GROUND + 3.0, tint(110, 104, 84), True)
    r.shelf(2.8, -3.7, 4.7, -3.25, GROUND + 3.0, "+z")
    r.litter(0.8, 1.6, GROUND)
    r.litter(2.6, 2.3, GROUND + 3.0, "blood", 1.6, 1.6)
    return m, solid + [(-4.7, -4.5, 7.0, 7.2, -0.3, 6.0)], route, (-5.5, 5.5, -4.5, 8.0), r


def fire():
    front = [(-4.85, 3.0, 0.0, 2.7, "shutter"), (4.85, 3.0, 0.0, 2.7, "shutter_tag")]
    m, solid, route, top = model(1, 7.0, 5.0, door=(-2.6, 2.6), door_top=2.8, furnished=False, wall="RD_brick", colour=(0.95, 0.72, 0.66),
                                 trim=tint(186, 178, 156), base=FIRE_RED, window=(1.4, 1.1, 2.3), seed=41, front=front, parapet=1.3)
    yard(m, 7.0, 5.0, 12.5)
    m.box("RD_render", -3.4, 3.0, 5.0, 3.4, 3.75, 5.2, FIRE_RED, "-z")
    m.picture("fire", 0.0, 3.37, 5.21, 6.4, 0.66)
    for u in (-2.9, 2.62):
        m.picture("hazard", u + 0.14, 1.4, 5.08, 0.28, 2.6)
    u0, v0, u1, v1 = 4.6, -4.6, 6.8, -2.4    # the hose tower
    m.box("RD_brick", u0, 3.0, v0, u1, 9.2, v1, (0.95, 0.72, 0.66), "-y")
    for y in (5.6, 8.9):
        m.box("RD_render", u0 - 0.1, y, v0 - 0.1, u1 + 0.1, y + 0.2, v1 + 0.1, tint(186, 178, 156))
    for face, u, v in (("+z", 5.7, v1 + 0.02), ("-x", u0 - 0.02, -3.5)):
        for y in (4.7, 7.6):
            m.picture("dark", u, y, v, 0.8, 1.2, face)
    for u in (u0, u1 - 0.16):
        for v in (v0, v1 - 0.16):
            m.box("RD_render", u, 9.1, v, u + 0.16, 10.2, v + 0.16, METAL, "-y")
    m.box("RD_render", u0 - 0.3, 10.2, v0 - 0.3, u1 + 0.3, 10.45, v1 + 0.3, FIRE_RED)
    m.drum("RD_render", 5.7, -3.5, 10.45, 11.1, 0.28, METAL, 8)    # the siren
    m.drum("RD_render", 5.7, -3.5, 11.1, 11.35, 0.5, METAL, 8)
    lines(m, (-2.7, 2.7), 5.2, 12.0)
    m.box("RD_render", -6.0, 3.06, -2.6, -4.2, 4.0, -1.0, METAL, "-y")
    m.picture("vent", -5.1, 4.01, -1.8, 1.2, 1.2, "+y")
    r = Room()
    r.lockers(-1.0, 4.0, -4.7, GROUND, FIRE_RED)
    r.shelf(6.2, -1.4, 6.7, 2.4, GROUND, "-x")
    r.counter(3.6, -1.6, 5.2, -0.8, GROUND, WOOD, 0.8)
    for k in range(4):    # hoses, rolled
        r.m.drum("RD_render", 5.6, 3.0 - k * 0.01, GROUND + k * 0.14, GROUND + k * 0.14 + 0.12, 0.42 - k * 0.03, tint(150, 120, 60), 10)
    r.stop(5.2, 6.0, 2.6, 3.4, GROUND, GROUND + 0.55)
    r.litter(1.6, 0.6, GROUND)
    return m, solid, route, (-7.5, 7.5, -5.5, 13.0), r


def fuel():
    front = [(-1.85, 1.9, 0.5, 2.4, "shop"), (1.85, 1.9, 0.5, 2.4, "boards")]
    k, solid, route, top = model(1, 3.0, 2.5, furnished=False, colour=CREAM, trim=tint(120, 116, 104), base=ORANGE, seed=51, front=front,
                                 window=(1.0, 1.2, 2.2), margin=1.3)
    back = -4.0    # the kiosk stands behind the pumps
    m = Model()
    graft(m, k, 0, back)
    solid = [(u0, u1, v0 + back, v1 + back, y0, y1) for u0, u1, v0, v1, y0, y1 in solid]
    route = [(u, v + back, y) for u, v, y in route[:2]] + [(-1.6, route[2][1] + back, route[2][2])]
    yard(m, 5.8, -1.4, 7.3)
    y = 4.1    # the canopy: a deep fascia with an orange stripe, lamps under it
    m.box("RD_render", -5.0, y, 0.5, 5.0, y + 0.85, 6.5, CREAM)
    for v, face in ((6.52, "+z"), (0.48, "-z")):
        s = 1 if face == "+z" else -1
        m.box("RD_render", -5.03, y + 0.12, min(v, v - s * 0.05), 5.03, y + 0.4, max(v, v - s * 0.05), ORANGE)
        m.picture("fuel", 2.4, y + 0.5, v + s * 0.03, 3.4, 0.62, face)
    for u, face in ((5.02, "+x"), (-5.02, "-x")):
        s = 1 if face == "+x" else -1
        m.box("RD_render", min(u, u - s * 0.05), y + 0.12, 0.5, max(u, u - s * 0.05), y + 0.4, 6.5, ORANGE)
        m.picture("fuel", u + s * 0.03, y + 0.5, 3.5, 3.2, 0.6, face)
    for u in (-3.2, 0.0, 3.2):
        m.box("RD_render", u - 0.5, y - 0.06, 2.6, u + 0.5, y, 4.4, (1.3, 1.3, 1.2), "+y")
    posts = [(u - 0.18, 0.0, v - 0.18, u + 0.18, y, v + 0.18) for u in (-4.5, 4.5) for v in (1.0, 6.0)]
    m.boxes("RD_render", posts, METAL, "-y +y")
    pumps = []
    for u in (-1.8, 1.8):
        m.box("RD_render", u - 0.75, 0.0, 2.2, u + 0.75, 0.18, 4.8, KERB, "-y")
        m.box("RD_render", u - 0.32, 0.18, 3.1, u + 0.32, 1.25, 3.9, ORANGE, "-y")
        m.box("RD_render", u - 0.36, 1.25, 3.05, u + 0.36, 1.85, 3.95, CREAM, "")
        for face, s in (("+x", 1), ("-x", -1)):
            m.picture("dark", u + s * 0.37, 1.55, 3.5, 0.6, 0.36, face)
            m.beam("RD_render", (u + s * 0.4, 1.2, 3.25), (u + s * 0.52, 0.45, 3.45), 0.05, DARK)    # the hose hangs
            m.beam("RD_render", (u + s * 0.52, 0.45, 3.45), (u + s * 0.4, 1.0, 3.75), 0.05, DARK)
        for v in (2.4, 4.6):
            m.post("RD_render", u, v, 0.18, 1.0, 0.14, ORANGE, True)
        pumps.append((u - 0.36, 0.0, 3.05, u + 0.36, 1.85, 3.95))
    m.post("RD_render", 5.35, 6.85, 0.0, 5.6, 0.2, METAL)    # the price board by the road
    m.box("RD_render", 4.6, 4.0, 6.72, 5.75, 6.2, 6.98, CREAM)
    for v, face in ((6.99, "+z"), (6.71, "-z")):
        m.picture("fuel", 5.18, 5.85, v, 1.1, 0.4, face)
        m.picture("no_fuel", 5.18, 5.2, v, 1.1, 0.32, face)
        m.picture("hazard", 5.18, 4.3, v, 1.1, 0.22, face)
    m.picture("no_fuel", 0.0, 2.82, back + 2.59, 3.2, 0.4)
    m.box("RD_render", 3.1, 0.0, -2.6, 3.9, 1.3, -1.7, PALE, "-y")    # the ice chest, open and empty
    m.drum("RD_render", -3.5, -2.2, 0.0, 0.9, 0.3, tint(60, 84, 70), 8)
    m.picture("blood", -0.4, 0.045, 5.6, 1.4, 1.6, "+y", (0.3, 0.3, 0.3))    # old oil
    m.picture("papers", 1.2, 0.045, 0.2, 2.6, 2.0, "+y")
    r = Room()
    r.shelf(2.2, -5.8, 2.7, -3.0, GROUND, "-x")
    r.shelf(-0.4, -6.2, 1.8, -5.75, GROUND, "+z")
    r.counter(0.7, -3.3, 1.9, -2.8, GROUND, ORANGE)
    r.litter(0.2, -4.2, GROUND)
    solid += post_solids(posts) + post_solids(pumps) + [(5.25, 5.45, 6.75, 6.95, -0.3, 5.6), (3.1, 3.9, -2.6, -1.7, -0.3, 1.3)]
    return m, solid, route, (-6.0, 6.0, -7.0, 7.5), r


# kind: (maker, (v of the room's middle, half its side))
KINDS = {"Svc_hospital": (hospital, (0.0, 4.75)), "Svc_clinic": (clinic, (0.0, 3.75)), "Svc_police": (police, (0.0, 3.75)),
         "Svc_fire": (fire, (0.0, 4.75)), "Svc_fuel": (fuel, (-4.0, 2.25))}


def wanted():
    at = lambda name: concept.world(PLACES[name][0])
    return ([("Svc_hospital", concept.world((430, 505))), ("Svc_police", concept.world((478, 540))),
             ("Svc_fire", concept.world((1000, 690))), ("Svc_police", concept.world((955, 722)))]
            + [("Svc_clinic", at(n)) for n in ("Clinic North", "Clinic East", "Clinic South")]
            + [("Svc_fuel", at(n)) for n in ("Fuel North East", "Fuel North West", "Fuel Central", "Fuel South",
                                             "Fuel South East")]
            + [("Svc_fuel", concept.world((290, 575))),     # the port road
               ("Svc_fuel", concept.world((385, 425)))])    # City A's outskirts


def road_mask(only=("",)):
    """1 m raster of map_roads.glb (roads, runway, jetties, prison wall), or of the pieces whose
    names start with one of `only`."""
    glb = Glb(ROADS)
    mask = np.zeros((int(GRID * CELL) + 1,) * 2, np.uint8)
    for node in glb.doc["nodes"]:
        if not node.get("name", "").startswith(tuple(only)):
            continue
        for prim in glb.doc["meshes"][node["mesh"]]["primitives"]:
            attrs, tris = glb.primitive_arrays(prim)
            p = attrs["POSITION"][:, (0, 2)] + SPAWN
            for tri in tris:
                cv2.fillConvexPoly(mask, np.round(p[tri] * 4).astype(np.int32), 1, 8, 2)
    assert mask.sum() > 10000, "roads not read"
    return mask


def inside(quad, x, z):
    edges = np.roll(quad, -1, 0) - quad
    side = np.array([e[0] * (z - q[1]) - e[1] * (x - q[0]) for q, e in zip(quad, edges)])
    return (side >= 0).all(0) | (side <= 0).all(0)


ROUND = [(k * np.pi / 16, 0.0) for k in range(32)]


def find_plots(wants, plots, doors, rows, taken, rough=0.9, house=0.0, ways=lambda place: ROUND, gaps=(2.0, 5.0)):
    """A flat, dry plot by a road for each (kind, place, needed) of `wants`, as near its place as can
    be: (kind, x, y, z, yaw, quad, houses that stand on it). `plots` and `doors` give each kind's
    rectangle and the points inside and outside its door, `taken` the ground that may not be used,
    `house` how many metres further off is better than losing one more house, `ways` the turns to try
    and their cost in metres. A kind that is not needed is left out where nothing fits."""
    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    ground = sampler(heights)
    mask = road_mask()
    bounds = kit_bounds()
    bounds.update({n: (-HALF, HALF, -HALF, HALF) for n in ("Block3_A", "Block5_A")})
    homes = [(r[1], float(r[2]), float(r[4]), float(r[5])) for r in rows[1:] if r[0] == "B" and r[1] in bounds]
    home_at = np.array([(h[1], h[2]) for h in homes])
    home_quads = [corners(x, z, yaw, bounds[n]) for n, x, z, yaw in homes]
    taken, placed, razed = list(taken), [], set()

    def road_at(x, z):
        return mask[np.clip(np.round(z + SPAWN[1]).astype(int), 0, len(mask) - 1),
                    np.clip(np.round(x + SPAWN[0]).astype(int), 0, len(mask) - 1)]

    rows_, cols = np.nonzero(mask[::6, ::6])
    all_dots = np.stack([cols * 6 - SPAWN[0], rows_ * 6 - SPAWN[1]], 1)
    for kind, place, needed in wants:
        u0, u1, v0, v1 = plots[kind]
        gu, gv = (a.ravel() for a in np.meshgrid(np.arange(u0, u1 + 0.1, 0.8), np.arange(v0, v1 + 0.1, 0.8)))
        fu, fv = np.meshgrid(np.linspace(u0, u1, 5), np.arange(v1, v1 + 11.0, 1.0))
        # road points round the mark; the plot's front (+v) is turned to each of them
        dots = all_dots[np.linalg.norm(all_dots - place, axis=1) < 260]
        turns = np.array([(yaw, cost, gap) for yaw, cost in ways(place) for gap in gaps])
        yaw, cost, gap = (np.tile(turns[:, k], len(dots)) for k in range(3))
        x, z = to_world(np.repeat(dots[:, 0], len(turns)), np.repeat(dots[:, 1], len(turns)), yaw, 0.0, -(v1 + gap))
        far = np.hypot(x - place[0], z - place[1]) + cost
        # most of them stand on a road or away from one: out with those first
        some = slice(None, None, max(1, len(gu) // 24))
        keep = ~road_at(*to_world(x[:, None], z[:, None], yaw[:, None], gu[some], gv[some])).any(1)
        far, x, z, yaw = (a[keep] for a in (far, x, z, yaw))
        keep = road_at(*to_world(x[:, None, None], z[:, None, None], yaw[:, None, None], fu, fv)).any(1).all(1)
        far, x, z, yaw = (a[keep] for a in (far, x, z, yaw))
        best = (np.inf,)
        for score, x, z, yaw in sorted(zip(far.tolist(), x.tolist(), z.tolist(), yaw.tolist())):
            if score >= best[0]:
                break
            wx, wz = to_world(x, z, yaw, gu, gv)
            if road_at(wx, wz).any():
                continue
            g = ground(wx, wz)
            if g.min() < 0.8 or g.max() - g.min() > rough:
                continue
            y = float(g.max())
            door = ground(*to_world(x, z, yaw, *np.array(doors[kind], float).T))
            if y - float(door.min()) > 0.28:
                continue
            quad = corners(x, z, yaw, plots[kind])
            if any(overlap(quad, q) for q in taken):
                continue
            lost = [k for k in np.nonzero(np.linalg.norm(home_at - (x, z), axis=1) < 32)[0]
                    if k not in razed and overlap(quad, home_quads[k])]
            if any(homes[k][0].startswith("Block") for k in lost):
                continue
            if score + house * len(lost) < best[0]:
                best = (score + house * len(lost), kind, x, y, z, yaw, quad, lost)
        if len(best) == 1:
            if needed:
                raise SystemExit(f"no plot for {kind} near {np.round(place)}")
            print(f"no plot for {kind} near {np.round(place)}: left out")
            continue
        taken.append(best[6])
        razed.update(best[7])
        placed.append((*best[1:7], [home_quads[k] for k in best[7]]))
        print(f"{kind} {np.hypot(best[2] - place[0], best[4] - place[1]):.0f} m from its mark, at {best[2]:.0f},{best[4]:.0f}, {len(best[7])} houses gone")
    return placed


def clear_plots(placed, rows, solids, rooms, routes):
    """All four tables without what stood on the plots and in the houses that went."""
    quads = [q for p in placed for q in [p[5], *p[6]]]

    def left(table, columns):
        xz = np.array([[float(r[c]) for c in columns] for r in table[1:]])
        gone = np.logical_or.reduce([inside(q, xz[:, 0], xz[:, 1]) for q in quads])
        return [table[0]] + [r for r, g in zip(table[1:], gone) if not g]

    return left(rows, (2, 4)), left(solids, (0, 1)), left(rooms, (0, 1)), left(routes, (1, 2))


def main():
    kit = Glb(KIT)
    made = {}
    for kind, (make, room) in KINDS.items():
        m, solid, route, plot, inside_ = make()
        m.write(kit, kind)
        inside_.m.write(kit, "Int_" + kind)
        made[kind] = (solid + inside_.solid, route, plot, room)
    rows = read_csv(INSTANCES)
    if any(r[1].startswith("Svc_") for r in rows[1:]):
        compact(kit)
        kit.save(KIT)
        print("services already placed; meshes rebuilt")
        return

    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    ground = sampler(heights)
    placed = find_plots([(kind, place, True) for kind, place in wanted()], {k: m[2] for k, m in made.items()},
                        {k: [(0.0, m[1][0][1]), (0.0, m[1][0][1] - 1)] for k, m in made.items()}, rows, reserved_quads())
    before = len(rows)
    numbers = np.array(read_csv(SOLIDS)[1:], float)
    rows, solids, rooms, routes = clear_plots(placed, rows, read_csv(SOLIDS), read_csv(INTERIORS), read_csv(ROUTES))
    cleared = before - len(rows)

    car = next(r for r in rows[1:] if r[0] == "C" and r[1] == "Car_A")
    car_boxes = numbers[np.hypot(numbers[:, 0] - float(car[2]), numbers[:, 1] - float(car[4])) < 0.6]
    assert len(car_boxes), "no collider on the template car"
    for kind, x, y, z, yaw, quad, _ in placed:
        solid, route, plot, (room_v, half) = made[kind]
        for name in (kind, "Int_" + kind):
            rows.append(["B", name, f"{x:.3f}", f"{y:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + ["1.000"] * 3)
        solids += [solid_row((x, y, z, yaw), *b) for b in solid]
        rx, rz = to_world(x, z, yaw, 0.0, room_v)
        rooms.append([f"{rx:.2f}", f"{rz:.2f}", f"{half:.2f}"])
        routes.append([kind, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in route for c in p])
        # parked cars: the hospital's lot and the police yard
        for u, v in {"Svc_hospital": ((-5.6, 10.5), (5.6, 12.0), (5.6, 6.8)), "Svc_police": ((-3.2, 6.0),)}.get(kind, ()):
            px, pz = to_world(x, z, yaw, u, v)
            py = float(ground(px, pz))
            rows.append(["C", "Car_A", f"{px:.3f}", f"{py:.3f}", f"{pz:.3f}", f"{yaw:.4f}"] + car[6:9])
            for b in car_boxes:
                turn = b[4] + float(car[5]) - yaw
                solids.append([f"{px:.3f}", f"{pz:.3f}", f"{b[2]:.3f}", f"{b[3]:.3f}", f"{turn:.4f}",
                               f"{py + b[5] - float(car[3]):.3f}", f"{b[6]:.3f}"])

    save_instances(rows)
    write_csv(SOLIDS, solids)
    write_csv(INTERIORS, rooms)
    write_csv(ROUTES, routes)
    compact(kit)
    kit.save(KIT)
    names = [r[1] for r in rows[1:]]
    count = {k: names.count(k) for k in made}
    assert count == {"Svc_hospital": 1, "Svc_clinic": 3, "Svc_police": 2, "Svc_fire": 1, "Svc_fuel": 7}, count
    print(f"cleared {cleared} instances, {sum(len(p[6]) for p in placed)} houses; {count}")


if __name__ == "__main__":
    main()
