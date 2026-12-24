#!/usr/bin/env python3
"""The rest of the island's public buildings: village police and fire posts, a bus station, schools,
town hall, post offices, libraries, supermarkets, substations and water works.

    python tools/add_civic.py

Run after forests.py and before world_streets.py. What a settlement gets follows from its size in
`PLACES`, so new settlements get theirs without a change here. Each building is a `Svc_` kind on a
paved plot by the road, with its furniture (`Int_Svc_`), room and door route; the fire engines, police
cars and buses beside them are `Cv_` kinds. Whatever stood on a plot is taken away.
"""
import numpy as np

import concept
from add_blocks import WOOD, model, save_instances
from add_landmarks import Island
from add_services import FIRE_RED, KINDS, NAVY, ROUND, Room, clear_plots, find_plots, graft, lines
from fix_buildings import INTERIORS, KIT, ROUTES, SOLIDS, read_csv, solid_row, to_world, write_csv
from glb_edit import compact
from grow_island import corners, kit_bounds
from rework_map import PLACES
from world_kit import DARK, GROUND, METAL, TRIM, Model, roof_plant, tint
from world_landmarks import BLUE, CONCRETE, GREEN, RED, RUST, SAND, TIMBER, WHITE, YELLOW, lattice
from world_props import bag, bus, fire_engine, made, police_car
from world_scenes import ASH, Scene

UP = GROUND + 3.0    # the first floor
STONE, SLATE, COPPER, TEAL = tint(172, 166, 148), tint(78, 80, 86), tint(82, 116, 104), tint(52, 88, 96)
INNER, BOARD = (0.6, 0.58, 0.52), tint(30, 52, 42)


# --- parts --------------------------------------------------------------------------------------

class Site(Scene):
    """A building's outside with its plot: the scene helpers on the building's own model and colliders."""

    def __init__(self, m=None, solid=()):
        super().__init__()
        self.m, self.solid = m or Model(), list(solid)
        if solid:    # a floor of its own: grass grows wherever nothing solid lies
            u0, _, v0, _, _, _ = np.min(solid, axis=0)
            _, u1, _, v1, _, _ = np.max(solid, axis=0)
            self.stop(u0, u1, v0, v1, -0.3, GROUND)

    def pad(self, u0, u1, v0, v1, colour=(1.4, 1.4, 1.35)):
        """Paving with a skirt, firm underfoot where the land falls away a little."""
        self.m.quad("RD_foundation", [(u0, 0.03, v1), (u1, 0.03, v1), (u1, 0.03, v0 - 0.3), (u0, 0.03, v0 - 0.3)], colour)    # under the doorstep too
        self.m.box("RD_render", u0, -0.5, v0, u1, 0.03, v1, (0.45, 0.44, 0.41), "+y -y")
        self.stop(u0, u1, v0, v1, -0.5, 0.03)

    def block(self, mat, u0, y0, v0, u1, y1, v1, colour, skip="-y"):
        """A box that is drawn and stops a body."""
        self.m.box(mat, u0, y0, v0, u1, y1, v1, colour, skip)
        self.stop(min(u0, u1), max(u0, u1), min(v0, v1), max(v0, v1), y0 if y0 > 0.1 else -0.3, y1)

    def gate(self, a, b, high=2.1):
        """A mesh gate leaf from its hinge `a` to `b`, left open."""
        (u0, v0), (u1, v1) = a, b
        with self.m.at((u0 + u1) / 2, 0, (v0 + v1) / 2, float(np.arctan2(v0 - v1, u1 - u0))):
            w = float(np.hypot(u1 - u0, v1 - v0))
            self.m.both("fence", 0, high / 2, 0, w, high)
            for y in (0.08, high):
                self.m.beam("RD_render", (-w / 2, y, 0), (w / 2, y, 0), 0.06, METAL, 4)
            for u in (-w / 2, w / 2):
                self.m.post("RD_render", u, 0, 0.0, high, 0.06, METAL)

    def pole(self, u, v, high, size=0.12, colour=METAL):
        self.m.post("RD_render", u, v, 0.0, high, size, colour, True)
        self.stop(u - size / 2, u + size / 2, v - size / 2, v + size / 2, -0.3, high)


class Inside(Room):
    """Rooms: thin walls with doorways, desks, benches, racks."""

    def wall(self, a, b, y, gaps=(), colour=INNER, high=2.78):
        """A wall from `a` to `b`, along u or v, open from the floor to 2.15 m over each (from, to) of `gaps`."""
        axis = 0 if a[1] == b[1] else 1
        lo, hi, at = min(a[axis], b[axis]), max(a[axis], b[axis]), a[1 - axis]

        def piece(p, q, y0, y1):
            box = (p, at - 0.06, q, at + 0.06) if axis == 0 else (at - 0.06, p, at + 0.06, q)
            self.m.box("RD_render", box[0], y0, box[1], box[2], y1, box[3], colour, "-y +y" if y0 == y else "+y")
            self.stop(box[0], box[2], box[1], box[3], y0, y1)

        for g0, g1 in sorted(gaps):
            piece(lo, g0, y, y + high)
            piece(g0, g1, y + 2.15, y + high)
            lo = g1
        piece(lo, hi, y, y + high)

    def table(self, u, v, y, w=1.2, d=0.6, h=0.74, colour=WOOD):
        self.m.box("RD_render", u - w / 2, y + h - 0.05, v - d / 2, u + w / 2, y + h, v + d / 2, colour)
        for s in (-1, 1):
            self.m.box("RD_render", u + s * (w / 2 - 0.06), y, v - d / 2 + 0.05, u + s * (w / 2 - 0.1), y + h - 0.05, v + d / 2 - 0.05, DARK, "-y +y")
        self.stop(u - w / 2, u + w / 2, v - d / 2, v + d / 2, y, y + h)

    def chair(self, u, v, y, yaw=0.0, colour=TIMBER):
        """No collider: a body pushes past it."""
        with self.m.at(u, y, v, yaw):
            self.m.box("RD_render", -0.2, 0.42, -0.2, 0.2, 0.46, 0.2, colour)
            self.m.box("RD_render", -0.2, 0.46, -0.21, 0.2, 0.88, -0.17, colour, "-y")
            for a in (-0.17, 0.17):
                self.m.box("RD_render", a - 0.02, 0.0, -0.18, a + 0.02, 0.42, 0.18, DARK, "-y +y")

    def bench(self, u, v, y, w=2.0, along="x", colour=TIMBER):
        a, b = (w / 2, 0.22) if along == "x" else (0.22, w / 2)
        self.m.box("RD_render", u - a, y + 0.4, v - b, u + a, y + 0.47, v + b, colour)
        for s in (-0.8, 0.8):
            p, q = (u + s * a, v) if along == "x" else (u, v + s * b)
            self.m.box("RD_render", p - 0.05, y, q - 0.05, p + 0.05, y + 0.4, q + 0.05, DARK, "-y +y")
        self.stop(u - a, u + a, v - b, v + b, y, y + 0.47)

    def rack(self, u0, v0, u1, v1, y, facings, name="bookcase", h=1.9, colour=TIMBER):
        """A free-standing rack with `name` on each of its `facings`."""
        self.m.box("RD_render", u0, y, v0, u1, y + h, v1, colour, "-y")
        u, v = (u0 + u1) / 2, (v0 + v1) / 2
        for f in facings:
            at, w = {"+z": ((u, v1 + 0.02), u1 - u0), "-z": ((u, v0 - 0.02), u1 - u0), "+x": ((u1 + 0.02, v), v1 - v0), "-x": ((u0 - 0.02, v), v1 - v0)}[f]
            n = max(1, int(round(w / 2.4)))
            for k in range(n):    # the picture side by side, not stretched
                d = (k + 0.5) * w / n - w / 2
                p, q = (at[0] + d, at[1]) if f[1] == "z" else (at[0], at[1] + d)
                self.m.picture(name, p, y + h / 2, q, w / n, h - 0.1, f)
        self.stop(u0, u1, v0, v1, y, y + h)


def gable(m, hu, hv, y, rise, roof, colour, wall, tone, over=0.4, along="u", u=0.0, v=0.0):
    """A pitched roof on walls that end at `y`, half `hu` along its ridge and `hv` across, with its ends filled."""
    drop, e, f = rise * over / hv, hu + over, hv + over
    with m.at(u, 0, v, 0.0 if along == "u" else np.pi / 2):
        for s in (1, -1):
            c = [(-e, y - drop, s * f), (e, y - drop, s * f), (e, y + rise, 0.0), (-e, y + rise, 0.0)]
            m.sheet(roof, c if s > 0 else [c[1], c[0], c[3], c[2]], colour)
            c = [(s * hu, y, hv), (s * hu, y, -hv), (s * hu, y + rise, -0.01), (s * hu, y + rise, 0.01)]
            m.quad(wall, c if s > 0 else [c[1], c[0], c[3], c[2]], tone)
        m.box("RD_render", -e, y + rise - 0.05, -0.12, e, y + rise + 0.07, 0.12, DARK, "-y")


def hip(m, hu, hv, y, rise, roof, colour, over=0.45):
    """A roof that slopes to all four sides, its ridge along u."""
    drop, e, f, r = rise * over / hv, hu + over, hv + over, max(hu - hv, 0.01)
    for s in (1, -1):
        m.sheet(roof, [(-s * e, y - drop, s * f), (s * e, y - drop, s * f), (s * r, y + rise, 0.0), (-s * r, y + rise, 0.0)], colour)
        m.sheet(roof, [(s * e, y - drop, s * f), (s * e, y - drop, -s * f), (s * r, y + rise, -s * 0.01), (s * r, y + rise, s * 0.01)], colour)
    m.box("RD_render", -r - 0.1, y + rise - 0.05, -0.12, r + 0.1, y + rise + 0.07, 0.12, DARK, "-y")


def clock(m, y, v, r=0.55, hour=0.6):
    """A stopped clock on a wall that faces +v."""
    ring = [(r * np.sin(t), r * np.cos(t)) for t in np.arange(12) * np.pi / 6]
    for k in range(0, 10, 2):
        m.quad("RD_render", [(a, y + b, v) for a, b in (ring[0], ring[k + 1], ring[k + 2], ring[k + 3])][::-1], tint(196, 192, 172))
    for a, b in zip(ring, ring[1:] + ring[:1]):
        m.beam("RD_render", (a[0], y + a[1], v), (b[0], y + b[1], v), 0.08, DARK, 3)
    m.beam("RD_render", (0, y, v + 0.03), (r * 0.8 * np.sin(hour), y + r * 0.8 * np.cos(hour), v + 0.03), 0.05, DARK, 3)
    m.beam("RD_render", (0, y, v + 0.03), (-r * 0.5, y + r * 0.15, v + 0.03), 0.07, DARK, 3)


# --- the buildings: (site, rooms' furniture, route, plot, rooms as (u, v, half), what is parked) --

def police_post():
    """A village police house: a cottage with a slate roof, a blue lamp and a fenced car yard."""
    m, solid, route, top = model(1, 4.6, 3.6, furnished=False, wall="RD_brick", colour=(0.86, 0.8, 0.74), trim=tint(176, 172, 158), base=NAVY,
                                 window=(1.0, 1.05, 2.15), spacing=2.6, seed=81, parapet=0.02, boarded=0.3, broken=0.2,
                                 front=[(-2.9, 1.5, 1.0, 2.2, "boards"), (2.7, 1.5, 1.0, 2.2, "glass")])
    s = Site(m, solid)
    s.pad(-4.9, 10.4, 3.6, 8.0)
    s.pad(4.6, 10.4, -3.6, 3.6)
    gable(m, 4.6, 3.6, top + 0.1, 2.3, "RD_roof_shingle", (0.75, 0.8, 0.9), "RD_brick", (0.86, 0.8, 0.74))
    gable(m, 0.75, 1.5, 2.75, 0.85, "RD_roof_shingle", (0.75, 0.8, 0.9), "RD_render", NAVY, 0.15, "v", 0.0, 4.3)
    for u in (-1.3, 1.3):
        s.pole(u, 4.9, 2.75, 0.16, tint(176, 172, 158))
    m.box("RD_brick", -3.5, top + 0.6, -1.3, -2.7, top + 3.4, -0.6, (0.8, 0.74, 0.7), "-y")
    m.picture("police_post", 0.0, 2.93, 5.21, 2.7, 0.33)
    m.picture("star", 0.0, 3.32, 5.07, 0.4, 0.4)
    s.pole(-4.4, 7.4, 3.0, 0.12, NAVY)    # the blue lamp by the road
    m.box("RD_render", -4.62, 3.0, 7.18, -4.18, 3.5, 7.62, tint(60, 96, 168))
    m.drum("RD_render", -4.4, 7.4, 3.5, 3.75, 0.34, NAVY, 4, False, 0.0)
    s.fence((4.9, 7.8), (5.6, 7.8))
    s.fence((9.0, 7.8), (10.2, 7.8))
    s.fence((10.2, -3.4), (10.2, 7.8))
    s.fence((4.9, -3.4), (10.2, -3.4))
    s.gate((9.0, 7.7), (9.4, 5.0))
    m.picture("tag_help", 7.4, 1.3, -3.36, 2.6, 0.7)
    m.picture("poster_missing", -1.0, 1.5, 3.68, 0.45, 0.6)
    m.picture("poster_zone", 1.15, 1.5, 3.68, 0.45, 0.6)
    m.picture("papers", -0.8, 0.05, 6.2, 2.4, 1.8, "+y")
    m.picture("blood", 6.4, 0.05, 5.6, 1.4, 1.6, "+y")
    r = Inside()
    r.counter(1.1, 0.7, 3.6, 1.25, GROUND, NAVY)
    r.m.picture("enquiries", 2.3, GROUND + 0.6, 1.26, 1.8, 0.24)
    r.lockers(-4.2, -2.2, -3.33, GROUND, tint(70, 80, 88))
    r.rack(-4.3, -1.6, -3.95, 1.2, GROUND, ["+x"], "goods")
    r.wall((1.5, -3.35), (1.5, -0.9), GROUND)    # the cell, its door bent open
    r.bars(3.0, 4.3, GROUND, ("x", -0.9))
    r.bars(1.55, 1.85, GROUND, ("x", -0.9))
    r.bed(3.8, -2.2, GROUND, tint(110, 104, 84), True)
    r.table(-2.6, 2.4, GROUND)
    r.chair(-2.6, 1.8, GROUND, 0.4)
    r.litter(0.0, 1.8, GROUND)
    r.litter(2.6, -1.9, GROUND, "blood", 1.2, 1.3)
    r.m.picture("tag_out", 1.44, GROUND + 1.4, -2.2, 1.9, 0.5, "-x")
    return s, r, [*route[:2], (0.2, -0.2, GROUND), (2.4, -0.3, GROUND), (2.4, -1.7, GROUND)], (-5.2, 10.7, -4.4, 8.2), [(0, 0, 3.3)], \
        [("Cv_police_car", 7.3, 1.6, 0.12)]


def fire_post():
    """A volunteer fire brigade: one tall bay in a red shed, its hoses still hung to dry on a steel tower."""
    skin, roof = tint(140, 56, 44), tint(96, 98, 98)
    m, solid, route, top = model(1, 3.8, 5.5, door=(-1.8, 1.8), door_top=2.75, furnished=False, wall="RD_sheet", colour=skin, trim=tint(182, 174, 152),
                                 base=tint(90, 86, 80), window=(1.1, 1.2, 2.1), spacing=3.2, seed=83, front=[], parapet=0.02, boarded=0.2, broken=0.3)
    s = Site(m, solid)
    s.pad(-3.9, 7.2, 5.5, 15.0)
    s.pad(3.8, 7.2, -5.5, 5.5)
    gable(m, 5.5, 3.8, top + 0.1, 2.1, "RD_sheet", roof, "RD_sheet", skin, 0.5, "v")
    m.picture("fire_post", 0.0, 3.62, 5.62, 5.4, 0.66)
    m.picture("vent", 0.0, 4.55, 5.53, 0.8, 0.8)
    for k in range(5):    # the bay's door rolled up over the opening
        m.beam("RD_render", (-1.8, 2.72, 5.0 - 0.12 * k), (1.8, 2.72, 5.0 - 0.12 * k), 0.13, METAL, 4)
    for u in (-2.0, 1.72):
        m.picture("hazard", u + 0.14, 1.2, 5.58, 0.28, 2.2)
    lattice(m, (5.6, 0.0, -3.6), (5.6, 9.0, -3.6), 1.7, METAL, 5, 0.14)    # the hose tower
    for a in (-0.85, 0.85):
        for b in (-0.85, 0.85):
            s.stop(5.6 + a - 0.12, 5.6 + a + 0.12, -3.6 + b - 0.12, -3.6 + b + 0.12, -0.3, 9.0)
    m.drum("RD_sheet", 5.6, -3.6, 9.0, 9.9, 1.6, skin, 4, False, 0.0)
    m.drum("RD_render", 5.6, -3.6, 9.7, 10.4, 0.24, METAL, 8)
    for k, (a, low) in enumerate(((-0.5, 1.2), (-0.15, 0.6), (0.2, 2.4), (0.55, 1.0))):
        m.box("RD_render", 5.55 + a, low, -3.66, 5.67 + a, 8.8, -3.56, tint(158, 142, 100) if k % 2 else tint(128, 66, 48), "+y")
    m.drum("RD_render", 4.6, 4.2, 0.03, 1.0, 0.35, FIRE_RED, 8)
    m.picture("tag_hear", -3.86, 1.5, 0.4, 3.4, 0.85, "-x")
    m.picture("arrow", -1.9, 0.05, 11.0, 0.9, 2.2, "+y")
    m.picture("papers", -1.4, 0.05, 9.4, 2.4, 1.8, "+y")
    r = Inside()
    r.lockers(-3.5, -0.5, -5.2, GROUND, FIRE_RED)
    r.rack(3.1, -4.6, 3.5, -1.6, GROUND, ["-x"], "goods")
    r.table(2.7, 1.2, GROUND, 0.9, 2.0)
    r.bed(2.6, -3.6 + 6.9, GROUND, tint(120, 84, 58))    # they slept beside the engine
    r.bench(-3.2, 1.6, GROUND, 2.6, "z")
    for k in range(4):
        r.m.drum("RD_render", -3.0, -2.6, GROUND + k * 0.14, GROUND + k * 0.14 + 0.12, 0.42 - k * 0.03, tint(150, 120, 60), 10)
    r.stop(-3.4, -2.6, -3.0, -2.2, GROUND, GROUND + 0.55)
    for k in range(3):    # coats on their pegs
        r.m.sheet("RD_render", [(-3.5, GROUND + 0.7, 2.6 + 0.7 * k), (-3.5, GROUND + 0.7, 3.1 + 0.7 * k), (-3.5, GROUND + 1.8, 3.0 + 0.7 * k), (-3.5, GROUND + 1.8, 2.7 + 0.7 * k)][::-1], tint(150, 124, 60))
    r.litter(0.4, -1.0, GROUND, "blood", 1.6, 1.8)
    return s, r, [*route[:2], (0.0, 0.0, GROUND), (0.6, -3.6, GROUND)], (-4.4, 7.4, -6.2, 15.2), [(0, -1.6, 3.4), (0, 1.8, 3.4)], \
        [("Cv_fire_engine", 3.1, 10.8, 0.05)]


def bus_station():
    """The bus station: a glazed waiting hall under a wing roof that runs out over three bays."""
    front = [(-6.2, 2.4, 0.4, 2.5, "shop"), (-3.2, 2.4, 0.4, 2.5, "dark"), (3.2, 2.4, 0.4, 2.5, "shop"), (6.2, 2.4, 0.4, 2.5, "boards")]
    m, solid, route, top = model(1, 8.0, 3.8, door=(-1.1, 1.1), door_top=2.45, furnished=False, colour=tint(186, 184, 170), trim=tint(92, 104, 108), base=TEAL,
                                 window=(1.8, 1.2, 2.3), spacing=3.4, seed=85, front=front, boarded=0.2, broken=0.3)
    s = Site(m, solid)
    s.pad(-11.5, 11.5, 3.8, 20.5)
    for sign in (1, -1):    # the wing: up to the bays, down behind the hall, thin at its edges
        c = [(-11.0, 4.0, 1.0), (11.0, 4.0, 1.0), (11.0, 5.3, 9.6), (-11.0, 5.3, 9.6)]
        up = [(-11.0, 4.45, 1.0), (11.0, 4.45, 1.0), (11.0, 5.5, 9.6), (-11.0, 5.5, 9.6)]
        m.quad("RD_render", c if sign > 0 else up[::-1], tint(150, 148, 136) if sign > 0 else TEAL)
        a = [(sign * 11.0, 4.0, 1.0), (sign * 11.0, 5.3, 9.6), (sign * 11.0, 5.5, 9.6), (sign * 11.0, 4.45, 1.0)]
        m.quad("RD_render", a[::-1] if sign > 0 else a, TRIM)
    m.box("RD_render", -11.0, 5.2, 9.55, 11.0, 5.62, 9.7, TEAL)
    m.box("RD_render", -11.0, 3.98, 0.9, 11.0, 4.5, 1.05, TEAL)
    m.picture("bus_station", 0.0, 5.41, 9.72, 6.6, 0.4)
    for u in (-9.6, -3.4, 3.4, 9.6):    # raking columns
        m.beam("RD_render", (u, 0.0, 6.0), (u, 4.95, 7.4), 0.3, METAL)
        s.stop(u - 0.2, u + 0.2, 5.9, 6.7, -0.3, 2.2)
    for k, u in enumerate((-6.6, 0.0, 6.6)):
        m.box("RD_render", u - 2.5, 0.0, 8.0, u + 2.5, 0.16, 9.3, CONCRETE, "-y")
        s.stop(u - 2.5, u + 2.5, 8.0, 9.3, -0.3, 0.16)
        s.pole(u + 2.1, 8.3, 2.7, 0.08)
        m.both(f"bay_{k + 1}", u + 1.2, 2.5, 8.3, 2.0, 0.27)
        m.picture("timetable", u + 2.1, 1.5, 8.36, 0.45, 0.6)
        r_ = 0.05
        m.box("RD_render", u - 2.0, 0.55, 8.3, u - 0.2, 0.62, 8.7, TIMBER)
        for a in (-1.8, -0.4):
            m.box("RD_render", u + a - r_, 0.16, 8.35, u + a + r_, 0.55, 8.65, DARK, "-y +y")
        s.stop(u - 2.0, u - 0.2, 8.3, 8.7, -0.3, 0.62)
    lines(m, (-9.9, -3.3, 3.3, 9.9), 9.6, 19.8)
    m.box("RD_render", 9.6, 0.0, 19.2, 10.3, 7.2, 19.7, TEAL, "-y")    # the pylon by the road
    s.stop(9.6, 10.3, 19.2, 19.7, -0.3, 7.2)
    for face, v in (("+z", 19.72), ("-z", 19.18)):
        m.picture("bus_stop", 9.95, 6.3, v, 0.7, 0.95, face)
    m.box("RD_render", 7.0, 4.6, 19.36, 9.6, 5.1, 19.54, TEAL)
    m.both("bus_station", 8.3, 4.85, 19.45, 2.5, 0.42)
    m.picture("tag_out", -4.7, 1.2, 3.9, 0.9, 0.5)
    s.luggage(0.6, 6.6, 9, 31)
    s.luggage(-7.6, 7.2, 5, 32)
    m.picture("papers", 1.8, 0.05, 5.2, 3.0, 2.2, "+y")
    m.picture("blood", -4.4, 0.05, 11.0, 1.8, 2.2, "+y")
    bag(m, -5.6, 6.9, 1.4, SAND)
    r = Inside()
    r.wall((4.4, -3.55), (4.4, 1.9), GROUND, [(-0.4, 0.8)])    # the ticket office
    r.counter(4.0, -3.3, 4.34, -0.6, GROUND, TEAL)
    r.m.picture("tickets", 4.33, GROUND + 2.4, -2.0, 2.0, 0.27, "-x")
    r.table(6.6, -2.8, GROUND, 1.6, 0.7)
    r.chair(6.6, -2.1, GROUND, np.pi)
    r.rack(7.2, -1.6, 7.7, 1.6, GROUND, ["-x"], "goods")
    for v in (-0.9, 1.5):
        r.bench(-4.6, v, GROUND, 3.6)
    r.bench(-2.0, -3.0, GROUND, 2.6)
    r.rack(-7.7, -3.4, -5.6, -3.0, GROUND, ["+z"], "goods")
    r.m.picture("timetable", 0.0, GROUND + 1.6, -3.52, 1.2, 1.6)
    r.m.picture("no_bus", 0.0, GROUND + 2.55, -3.52, 2.0, 0.26)
    r.litter(1.4, 0.8, GROUND)
    r.litter(-6.4, 0.4, GROUND, "blood", 1.4, 1.6)
    return s, r, [*route[:2], (1.2, 0.2, GROUND), (3.6, 0.2, GROUND), (5.6, 0.2, GROUND)], (-11.6, 11.6, -4.6, 20.6), \
        [(-4, 0, 3.4), (0, 0, 3.4), (4, 0, 3.4)], [("Cv_bus", -6.6, 14.7, np.pi), ("Cv_bus_burnt", 6.7, 14.9, np.pi + 0.05)]


def school():
    """The school: two brick floors under a hipped roof, a bell cote over the entrance, a playground."""
    brick, pale = (1.02, 0.84, 0.74), tint(190, 182, 160)
    front = [(u, 1.7, 0.9, 2.45, k) for u, k in ((-8.4, "glass"), (-6.0, "boards"), (-3.6, "dark"), (3.6, "glass"), (6.0, "glass"), (8.4, "boards"))]
    m, solid, route, top = model(2, 10.0, 4.6, door=(-0.9, 0.9), door_top=2.4, furnished=False, wall="RD_brick", colour=brick, trim=pale, base=tint(96, 88, 78),
                                 window=(1.7, 0.9, 2.45), spacing=2.4, margin=1.6, seed=87, front=front, blank=("+x", "-x"), parapet=0.02, boarded=0.15, broken=0.25)
    s = Site(m, solid)
    s.pad(-10.3, 10.3, 4.6, 13.5, (1.2, 1.2, 1.18))
    hip(m, 10.0, 4.6, top + 0.1, 2.4, "RD_roof_shingle", (0.95, 0.72, 0.62))
    for a, b in ((-2.0, -1.12), (1.12, 2.0)):    # the entrance bay stands out and up through the eaves
        s.block("RD_brick", a, 0.0, 4.6, b, 7.6, 5.4, brick)
    m.box("RD_brick", -1.12, 2.62, 4.6, 1.12, 7.6, 5.4, brick)
    m.picture("dark", 0.0, 4.75, 5.41, 1.5, 1.5)
    clock(m, 6.75, 5.44)
    gable(m, 1.6, 2.0, 7.6, 1.4, "RD_roof_shingle", (0.95, 0.72, 0.62), "RD_brick", brick, 0.25, "v", 0.0, 3.8)
    for u in (-0.45, 0.45):
        m.post("RD_render", u, 4.6, 8.7, 10.2, 0.14, pale)
    m.drum("RD_sheet", 0.0, 4.6, 10.2, 11.2, 0.95, COPPER, 4, False, 0.0)
    m.drum("RD_render", 0.0, 4.6, 9.4, 9.9, 0.3, tint(120, 100, 56), 8, True, 0.12)    # the bell
    m.picture("school", 0.0, 3.25, 5.42, 3.7, 0.46)
    m.sheet("RD_render", [(-8.6, 3.0, 4.72), (-4.0, 3.12, 4.72), (-4.0, 3.72, 4.72), (-8.6, 3.62, 4.72)], tint(176, 170, 150))    # a bed sheet
    m.picture("shelter", -6.3, 3.37, 4.76, 4.2, 0.5)
    m.picture("tag_dead", 6.0, 0.55, 4.67, 2.8, 0.7)
    # the playground
    s.fence((-10.2, 13.3), (-1.6, 13.3), 0.7, False)
    s.fence((1.6, 13.3), (10.2, 13.3), 0.7, False)
    for u in (-10.2, 10.2):
        s.fence((u, 4.8), (u, 13.3), 0.7, False)
    s.pole(7.6, 9.0, 3.3, 0.12)
    m.box("RD_render", 6.9, 2.6, 9.06, 8.3, 3.6, 9.12, WHITE)
    m.beam("RD_render", (7.6, 2.85, 9.1), (7.6, 2.85, 9.6), 0.4, RED, 6)
    for k, (u, v) in enumerate(((0, 0), (0, 1), (-0.5, 2), (0.5, 2), (0, 3), (-0.5, 4), (0.5, 4), (0, 5))):    # hopscotch
        m.quad("RD_render", [(-6.0 + u * 0.9 + a, 0.045, 7.2 + v * 0.75 + b) for a, b in ((-0.4, 0.33), (0.4, 0.33), (0.4, -0.33), (-0.4, -0.33))], WHITE if k % 3 else YELLOW)
    for u in (-9.4, -7.4):    # a climbing frame
        for v in (10.6, 12.0):
            s.pole(u, v, 1.9, 0.07, BLUE)
    for v in (10.6, 12.0):
        m.beam("RD_render", (-9.4, 1.9, v), (-7.4, 1.9, v), 0.07, BLUE)
    for u in np.arange(-9.4, -7.3, 0.4):
        m.beam("RD_render", (u, 1.9, 10.6), (u, 1.9, 12.0), 0.05, RED, 3)
    s.luggage(3.4, 7.2, 6, 41)
    m.picture("papers", 1.4, 0.05, 8.4, 3.0, 2.2, "+y")
    m.picture("blood", 5.2, 0.05, 11.2, 1.6, 1.8, "+y")
    r = Inside()

    def classroom(u0, u1, y, cots=False):
        """Between the walls u0 and u1, the board on the outer wall."""
        side = 1 if u1 > 0 else -1
        wall = u1 if side > 0 else u0
        face = "-x" if side > 0 else "+x"
        r.m.box("RD_render", wall - side * 0.02, y + 0.9, 0.0, wall - side * 0.07, y + 2.1, 3.2, BOARD)
        r.m.picture("tag_hear" if cots else "tag_help", wall - side * 0.08, y + 1.5, 1.6, 2.6, 0.8, face)
        for i in range(3):
            for k in range(3):
                u, v = side * (3.4 + 1.65 * i), -0.2 + 1.4 * k
                if cots:
                    if (i + k) % 2 == 0 and k:
                        r.bed(u, v + 0.4, y, tint(130, 122, 100), i == 1)
                elif (i, k) != (0, 0):
                    r.table(u, v + 0.6, y, 0.6, 1.0, 0.68)
                    r.chair(u - side * 0.5, v + 0.6, y, side * np.pi / 2, (BLUE, RED, GREEN)[(i + k) % 3])
        r.litter(side * 6.0, 1.4, y)

    r.wall((-9.75, -1.6), (-1.9, -1.6), GROUND, [(-4.0, -2.8)])
    r.wall((1.9, -1.6), (9.75, -1.6), GROUND, [(2.6, 3.8)])
    r.wall((-1.9, -1.6), (-1.9, 4.35), GROUND)
    r.wall((1.9, -1.6), (1.9, 4.35), GROUND)
    classroom(-9.75, -1.9, GROUND, True)
    classroom(1.9, 9.75, GROUND)
    r.wall((-9.75, -1.6), (9.75, -1.6), UP, [(-3.8, -2.6), (2.6, 3.8)])
    r.wall((0.0, -1.6), (0.0, 4.35), UP)
    classroom(-9.75, 0.0, UP)
    classroom(0.0, 9.75, UP)
    r.lockers(4.6, 9.6, -4.32, GROUND, tint(74, 96, 84))
    r.lockers(4.6, 9.6, -4.32, UP, tint(74, 96, 84))
    r.m.picture("blood", 1.0, GROUND + 0.012, -2.6, 1.4, 1.6, "+y")
    walk = [*route[:2], (0.0, -2.6, GROUND), (3.2, -2.6, GROUND), (3.2, -0.9, GROUND), (3.2, -2.6, GROUND), *route[2:], (-3.2, -2.6, UP), (-3.2, -0.9, UP)]
    return s, r, walk, (-10.5, 10.5, -5.4, 13.6), [(-5.5, 0, 3.9), (0, 0, 3.9), (5.5, 0, 3.9)], []


def town_hall():
    """The town hall: a stone portico on four columns, a copper dome, council chamber upstairs."""
    front = [(-5.4, 1.2, 0.8, 2.5, "boards"), (-2.9, 1.2, 0.8, 2.5, "boards_x"), (2.9, 1.2, 0.8, 2.5, "dark"), (5.4, 1.2, 0.8, 2.5, "glass")]
    m, solid, route, top = model(2, 7.2, 5.4, door=(-0.9, 0.9), door_top=2.45, furnished=False, colour=STONE, trim=tint(196, 190, 172), base=tint(120, 116, 104),
                                 window=(1.2, 0.8, 2.5), spacing=2.5, margin=1.5, seed=89, front=front, parapet=1.0, boarded=0.25, broken=0.25)
    s = Site(m, solid)
    s.pad(-7.6, 7.6, 5.4, 12.5, (1.5, 1.48, 1.4))
    m.box("RD_foundation", -4.6, 0.0, 5.4, 4.6, 0.16, 8.6, (1.5, 1.48, 1.4), "-y -z")
    s.stop(-4.6, 4.6, 5.45, 8.6, -0.3, 0.16)
    for u in (-3.9, -1.65, 1.65, 3.9):
        m.box("RD_render", u - 0.48, 0.16, 7.42, u + 0.48, 0.5, 8.38, STONE, "-y")
        m.drum("RD_render", u, 7.9, 0.5, 5.7, 0.36, tint(190, 184, 166), 8, False, 0.3)
        m.box("RD_render", u - 0.45, 5.7, 7.45, u + 0.45, 6.0, 8.35, STONE)
        s.stop(u - 0.42, u + 0.42, 7.48, 8.32, -0.3, 6.0)
    m.box("RD_render", -4.6, 6.0, 5.4, 4.6, 6.7, 8.5, STONE, "-z")
    m.picture("town_hall", 0.0, 6.35, 8.52, 4.4, 0.52)
    gable(m, 1.55, 4.6, 6.7, 1.7, "RD_sheet", COPPER, "RD_render", STONE, 0.2, "v", 0.0, 6.95)
    clock(m, 7.35, 8.55, 0.42, 2.0)
    m.drum("RD_render", 0, -0.6, top - 1.0, top + 1.9, 1.9, STONE, 8, True)    # the drum and dome
    for t in np.arange(8) * np.pi / 4 + np.pi / 8:
        with m.at(1.9 * np.cos(np.pi / 8) * np.sin(t), 0, -0.6 + 1.9 * np.cos(np.pi / 8) * np.cos(t), t):
            m.picture("dark", 0.0, top + 0.9, 0.02, 0.7, 1.4)
    for y0, y1, r0, r1 in ((1.9, 2.1, 2.15, 2.15), (2.1, 3.0, 2.0, 1.65), (3.0, 3.6, 1.65, 0.95), (3.6, 3.8, 0.95, 0.2)):
        m.drum("RD_sheet", 0, -0.6, top + y0, top + y1, r0, COPPER, 8, False, r1)
    m.post("RD_render", 0, -0.6, top + 3.7, top + 6.6, 0.07, DARK)
    m.sheet("RD_render", [(0.04, top + 5.4, -0.6), (1.2, top + 5.2, -0.5), (1.3, top + 6.0, -0.65), (0.04, top + 6.4, -0.6)], NAVY)
    for u, low in ((-2.78, 2.9), (2.78, 1.7)):    # banners between the columns, one torn down on one side
        m.sheet("RD_render", [(u - 0.55, low, 7.9), (u + 0.55, low + 0.7, 7.9), (u + 0.55, 5.8, 7.9), (u - 0.55, 5.8, 7.9)], tint(120, 34, 28))
    m.picture("poster_zone", -1.35, 1.6, 5.48, 0.5, 0.7)
    m.picture("poster_strain", 1.35, 1.6, 5.48, 0.5, 0.7)
    s.bags((-4.4, 9.6), (-1.5, 9.6), 3, 51)
    s.bags((1.5, 9.6), (4.4, 9.6), 3, 52)
    m.picture("papers", 0.0, 0.05, 10.6, 3.2, 2.4, "+y")
    m.picture("blood", 2.6, 0.05, 11.2, 1.8, 2.0, "+y")
    r = Inside()
    r.counter(1.6, 0.2, 4.6, 0.9, GROUND, WOOD)
    r.m.picture("enquiries", 3.1, GROUND + 0.6, 0.91, 2.0, 0.27)
    r.wall((0.9, -1.3), (6.95, -1.3), GROUND, [(1.4, 2.6)])
    r.rack(3.4, -5.1, 6.9, -4.7, GROUND, ["+z"])
    r.table(5.0, -2.8, GROUND, 1.8, 0.8)
    r.chair(5.0, -3.5, GROUND)
    r.bench(-6.4, 2.6, GROUND, 3.0, "z")
    r.bench(-3.2, 4.6, GROUND, 2.6)
    r.litter(0.0, 1.6, GROUND)
    r.table(2.6, 1.0, UP, 5.6, 1.5)    # the council's table, chairs pushed back
    for k in range(5):
        r.chair(0.4 + 1.1 * k, 2.2 + 0.15 * (k % 2), UP, np.pi + 0.3 * (k % 3 - 1), tint(110, 44, 36))
        r.chair(0.4 + 1.1 * k, -0.2 - 0.12 * (k % 2), UP, 0.3 * (k % 2), tint(110, 44, 36))
    r.m.sheet("RD_render", [(6.9, UP + 0.6, 0.2), (6.9, UP + 0.6, 1.8), (6.9, UP + 2.3, 1.8), (6.9, UP + 2.3, 0.2)][::-1], NAVY)
    r.m.picture("star", 6.87, UP + 1.6, 1.0, 0.9, 0.9, "-x")
    r.rack(-4.6, 4.75, -1.4, 5.1, UP, ["-z"])
    r.litter(3.0, -1.4, UP, "blood", 1.8, 1.8)
    r.litter(-3.4, 1.0, UP)
    walk = [*route[:2], (0.0, -2.2, GROUND), (-3.0, -3.7, GROUND), *route[2:], (-1.4, -1.6, UP), (-1.4, 1.6, UP)]
    return s, r, walk, (-7.8, 7.8, -6.2, 12.6), [(-2, 0, 4.8), (2, 0, 4.8)], []


def post_office():
    """The post office: brick with a stepped gable, a red fascia, a pillar box, letters nobody sent."""
    brick = (0.95, 0.82, 0.7)
    m, solid, route, top = model(1, 4.8, 4.2, furnished=False, wall="RD_brick", colour=brick, trim=tint(196, 186, 160), base=tint(84, 78, 72),
                                 window=(1.0, 1.1, 2.3), spacing=2.6, seed=91, boarded=0.2, broken=0.2, parapet=0.5,
                                 front=[(-2.8, 2.4, 0.7, 2.4, "shop"), (2.8, 2.4, 0.7, 2.4, "boards")])
    s = Site(m, solid)
    s.pad(-5.0, 5.0, 4.2, 7.8)
    for k, (half, y) in enumerate(((4.2, 0.5), (3.1, 1.2), (2.0, 1.9), (1.0, 2.5))):    # steps of the gable
        y0 = top + 0.1 + (0 if k == 0 else (0.5, 1.2, 1.9)[k - 1])
        m.box("RD_brick", -half, y0, 3.75, half, top + 0.1 + y, 4.2, brick, "-y")
        m.box("RD_render", -half - 0.08, top + 0.1 + y, 3.7, half + 0.08, top + 0.2 + y, 4.26, tint(196, 186, 160), "-y")
    clock(m, top + 1.15, 4.24, 0.5, 4.0)
    m.box("RD_render", -4.8, 2.6, 4.2, 4.8, 3.2, 4.36, tint(124, 30, 24), "-z")
    m.picture("post_office", 0.0, 2.9, 4.37, 4.6, 0.52)
    m.sheet("RD_render", [(-4.4, 2.25, 5.3), (-1.2, 2.1, 5.35), (-1.2, 2.6, 4.3), (-4.4, 2.6, 4.3)], tint(124, 30, 24))
    m.drum("RD_render", 3.6, 6.6, 0.03, 1.45, 0.3, tint(130, 26, 20), 8)    # the pillar box, full
    m.drum("RD_render", 3.6, 6.6, 1.45, 1.6, 0.36, tint(130, 26, 20), 8)
    m.box("RD_render", 3.42, 1.18, 6.88, 3.78, 1.26, 6.93, DARK, "-z")
    s.stop(3.3, 3.9, 6.3, 6.9, -0.3, 1.6)
    m.picture("papers", 3.0, 0.05, 6.9, 1.9, 1.4, "+y")
    m.picture("papers", 0.6, 0.05, 5.6, 2.8, 2.0, "+y")
    m.picture("poster_missing", -1.05, 1.5, 4.28, 0.45, 0.62)
    m.picture("poster_missing", 1.05, 1.52, 4.28, 0.45, 0.62)
    m.box("RD_render", -3.4, top, -2.8, -2.0, top + 0.7, -1.6, METAL, "-y")
    r = Inside()
    r.wall((-4.55, -1.2), (4.55, -1.2), GROUND, [(-0.6, 0.6)])
    r.counter(1.0, 0.6, 4.4, 1.15, GROUND, tint(120, 40, 32))
    for u in np.arange(1.1, 4.4, 0.36):    # the grille over the counter
        r.m.post("RD_render", u, 0.85, GROUND + 1.1, GROUND + 2.1, 0.035, tint(150, 130, 72))
    r.m.beam("RD_render", (1.0, GROUND + 2.1, 0.85), (4.4, GROUND + 2.1, 0.85), 0.06, tint(150, 130, 72))
    r.lockers(-4.5, -1.0, -1.1, GROUND, tint(132, 112, 70))    # the private boxes
    r.table(-3.4, 2.6, GROUND, 1.0, 1.6, 1.0)
    r.rack(-4.5, -3.9, -1.6, -3.5, GROUND, ["+z"])
    r.rack(1.2, -3.9, 4.4, -3.5, GROUND, ["+z"], "goods")
    r.table(3.2, -2.0, GROUND, 2.0, 0.9)
    for k, (u, v) in enumerate(((-2.8, -2.4), (-1.9, -2.2), (3.0, -2.0))):    # mail sacks
        r.m.drum("RD_render", u, v, GROUND + (0.74 if k == 2 else 0.0), GROUND + (1.2 if k == 2 else 0.6), 0.32, SAND, 6, True, 0.16)
    for u, v in ((0.0, 2.0), (0.4, -2.4), (-2.0, 0.6)):
        r.litter(u, v, GROUND)
    return s, r, [*route[:2], (0.0, 0.2, GROUND), (0.0, -2.4, GROUND)], (-5.2, 5.2, -4.8, 8.0), [(0, 0, 3.9)], []


def library():
    """The public library: tall windows between stone piers under a copper barrel roof. Someone lived here."""
    front = [(-5.3, 1.1, 0.7, 2.75, "curtain"), (-3.0, 1.1, 0.7, 2.75, "boards"), (3.0, 1.1, 0.7, 2.75, "glass"), (5.3, 1.1, 0.7, 2.75, "curtain")]
    m, solid, route, top = model(1, 7.0, 4.4, door=(-0.8, 0.8), door_top=2.4, furnished=False, colour=tint(160, 146, 122), trim=tint(188, 176, 148),
                                 base=tint(92, 84, 72), window=(1.1, 0.7, 2.75), spacing=2.3, margin=1.6, seed=93, front=front, parapet=0.25, boarded=0.2, broken=0.15)
    s = Site(m, solid)
    s.pad(-7.3, 7.3, 4.4, 9.0, (1.3, 1.26, 1.15))
    t = np.linspace(0, np.pi, 9)
    ring = [(4.6 * np.cos(a), top + 0.12 + 2.5 * np.sin(a)) for a in t]
    for (v0, y0), (v1, y1) in zip(ring, ring[1:]):
        m.quad("RD_sheet", [(-7.2, y0, v0), (7.2, y0, v0), (7.2, y1, v1), (-7.2, y1, v1)], COPPER)
    for u, face in ((7.02, 1), (-7.02, -1)):    # the ends, with a round-headed window each
        for k in range(1, 8, 2):
            c = [(u, y, v) for v, y in (ring[0], ring[k], ring[k + 1], ring[min(k + 2, 8)])]
            m.quad("RD_render", c if face < 0 else c[::-1], tint(160, 146, 122))
        m.picture("dark", u + 0.02 * face, top + 1.2, 0.0, 1.8, 1.4, "+x" if face > 0 else "-x")
    for u in (-6.7, -4.15, -1.85, 1.85, 4.15, 6.7):    # piers
        s.block("RD_render", u - 0.22, 0.0, 4.4, u + 0.22, top + 0.1, 4.7, tint(188, 176, 148), "-y -z")
    m.box("RD_render", -2.0, 2.75, 4.4, 2.0, 3.5, 5.7, tint(188, 176, 148), "-z")
    for u in (-1.75, 1.75):
        m.drum("RD_render", u, 5.4, 0.03, 2.75, 0.17, tint(188, 176, 148), 6, False)
        s.stop(u - 0.17, u + 0.17, 5.23, 5.57, -0.3, 2.75)
    gable(m, 0.65, 2.0, 3.5, 0.9, "RD_sheet", COPPER, "RD_render", tint(188, 176, 148), 0.12, "v", 0.0, 5.05)
    m.picture("library", 0.0, 3.12, 5.72, 3.6, 0.45)
    for u in (-4.4, 4.4):    # stone planters gone to sticks
        s.block("RD_render", u - 1.1, 0.0, 7.2, u + 1.1, 0.55, 8.1, CONCRETE)
        for k in range(7):
            m.beam("RD_render", (u - 0.9 + 0.3 * k, 0.5, 7.65), (u - 1.0 + 0.33 * k, 1.1 + 0.2 * (k % 3), 7.6 + 0.1 * (k % 2)), 0.03, TIMBER, 3)
    m.picture("tag_help", -3.0, 0.9, 4.45, 1.6, 0.4)
    m.picture("papers", 1.2, 0.05, 6.8, 2.6, 2.0, "+y")
    r = Inside()
    for u in (2.0, 3.7, 5.4):    # the stacks
        r.rack(u - 0.2, -3.8, u + 0.2, 0.4, GROUND, ["+x", "-x"])
    r.rack(-6.7, -4.1, -1.2, -3.75, GROUND, ["+z"])
    r.rack(-6.7, 0.6, -6.35, 3.8, GROUND, ["+x"])
    r.counter(1.6, 2.2, 4.4, 2.8, GROUND, WOOD)
    r.table(-3.0, 2.8, GROUND, 2.0, 1.0)
    r.chair(-3.4, 2.0, GROUND, 0.2)
    r.chair(-2.6, 3.7, GROUND, np.pi)
    r.wall((-4.4, -3.7), (-4.4, -0.6), GROUND, colour=TIMBER, high=1.5)    # shelves laid up as a hide
    r.m.box("RD_render", -6.3, GROUND, -2.4, -4.8, GROUND + 0.18, -1.5, tint(96, 104, 110), "-y")
    r.m.box("RD_render", -6.2, GROUND + 0.18, -2.3, -5.7, GROUND + 0.3, -1.6, WHITE, "-y")
    for k in range(4):
        r.m.drum("RD_render", -5.0 + 0.16 * (k % 2), -1.0 + 0.2 * k, GROUND, GROUND + 0.14, 0.05, (RED, YELLOW)[k % 2], 6)
    r.m.picture("tag_hear", -4.47, GROUND + 0.8, -2.1, 2.2, 0.55, "-x")
    for k in range(9):    # books on the floor
        with r.m.at(0.2 + 0.55 * np.sin(k * 2.3), GROUND, -1.6 + 1.1 * np.cos(k * 1.7), k * 1.1):
            r.m.box("RD_render", -0.12, 0.0, -0.09, 0.12, 0.05, 0.09, (RED, GREEN, BLUE, SAND)[k % 4], "-y")
    r.litter(-0.6, 0.8, GROUND)
    return s, r, [*route[:2], (0.0, -2.8, GROUND), (-3.4, -3.0, GROUND)], (-7.5, 7.5, -5.2, 9.2), [(-3, 0, 3.8), (3, 0, 3.8)], []


def supermarket():
    """The supermarket: one long low hall, a glass front, a sign on a mast, its car park."""
    front = [(u, 2.5, 0.25, 2.5, k) for u, k in ((-9.0, "shop"), (-6.3, "boards"), (-3.6, "shop"), (3.6, "dark"), (6.3, "shop"), (9.0, "shutter_tag"))]
    m, solid, route, top = model(1, 11.0, 6.5, door=(-1.5, 1.5), door_top=2.5, furnished=False, colour=tint(178, 172, 156), trim=tint(108, 106, 98),
                                 base=tint(134, 52, 38), window=(1.2, 1.9, 2.5), spacing=4.6, seed=95, front=front, blank=("-z",), parapet=1.1, boarded=0.1, broken=0.4)
    s = Site(m, solid)
    s.pad(-11.3, 11.3, 6.5, 18.5, (0.95, 0.95, 0.95))
    m.box("RD_sheet", -11.1, 2.75, 6.5, 11.1, 4.1, 7.0, tint(134, 52, 38), "-z")    # a deep fascia, a slab over the walk
    m.box("RD_render", -11.1, 2.6, 6.5, 11.1, 2.78, 9.0, tint(150, 146, 132), "-z")
    m.box("RD_render", -4.2, 2.9, 7.0, 4.2, 4.95, 7.15, tint(196, 188, 164), "-z")
    m.box("RD_render", -4.2, 4.1, 6.5, 4.2, 4.95, 7.0, tint(196, 188, 164), "-z -y")
    m.picture("supermarket", 0.0, 3.95, 7.17, 7.6, 0.94)
    for u in (-10.4, -5.2, 5.2, 10.4):
        s.pole(u, 8.7, 2.6, 0.16)
    for u in (-3.8, 3.8):
        s.block("RD_render", u - 0.15, 0.0, 9.0, u + 0.15, 0.9, 9.3, YELLOW)
    s.pole(10.2, 17.6, 6.0, 0.24)    # the mast
    m.box("RD_render", 7.6, 5.2, 17.45, 10.9, 6.6, 17.75, tint(196, 188, 164))
    for v, face in ((17.77, "+z"), (17.43, "-z")):
        m.picture("supermarket", 9.25, 6.15, v, 3.1, 0.42, face)
        m.picture("no_fuel", 9.25, 5.6, v, 2.4, 0.3, face)
    lines(m, np.arange(-10.0, -0.9, 2.8), 12.0, 17.4)
    lines(m, np.arange(1.6, 8.0, 2.8), 12.0, 17.4)
    for k in range(4):    # trolleys, nested, and one on its side
        with m.at(-9.6 + 0.32 * k, 0.0, 9.9, np.pi / 2):
            m.both("fence", 0.0, 0.72, 0.42, 0.55, 0.45)
            m.both("fence", -0.27, 0.72, 0.0, 0.85, 0.45, "z")
            m.both("fence", 0.27, 0.72, 0.0, 0.85, 0.45, "z")
            m.beam("RD_render", (-0.27, 1.0, -0.42), (0.27, 1.0, -0.42), 0.04, RED, 3)
            m.box("RD_render", -0.24, 0.14, -0.35, 0.24, 0.18, 0.4, METAL)
    s.stop(-10.2, -8.2, 9.6, 10.2, -0.3, 1.0)
    s.crates(-7.0, 9.6, 3, TIMBER, 61)
    s.luggage(3.0, 11.4, 5, 62)
    m.picture("papers", 0.4, 0.05, 10.8, 3.4, 2.6, "+y")
    m.picture("blood", 1.8, 0.05, 9.8, 1.4, 1.8, "+y")
    m.picture("tag_out", -3.6, 0.85, 6.62, 2.3, 0.6)
    roof_plant(m, 11.0, 6.5, GROUND + 3.0, 12, tank=False)
    r = Inside()
    for u in (-8.2, -5.0, 5.0, 8.2):    # the aisles
        r.rack(u - 0.45, -3.9, u + 0.45, 1.6, GROUND, ["+x", "-x"], "goods", 1.8, (0.42, 0.41, 0.38))
    for u in (-2.0, 1.9):
        r.rack(u - 0.45, -3.9, u + 0.45, 0.4, GROUND, ["+x", "-x"], "goods", 1.8, (0.42, 0.41, 0.38))
    r.counter(-10.6, -6.2, -1.6, -5.5, GROUND, tint(150, 160, 160), 0.8)    # the freezers
    r.wall((2.4, -6.25), (2.4, -4.7), GROUND)
    for u in (-6.0, -3.9, 3.9, 6.0):    # the tills
        r.counter(u - 0.35, 2.9, u + 0.35, 4.9, GROUND, tint(134, 52, 38), 0.9)
        r.m.box("RD_render", u - 0.2, GROUND + 0.95, 3.4, u + 0.2, GROUND + 1.3, 3.75, DARK, "-y")
    r.m.picture("no_fuel", 0.0, GROUND + 2.5, 6.2, 2.6, 0.32, "-z")
    r.litter(0.0, 2.2, GROUND, "papers", 3.0, 2.2)
    r.litter(-3.4, -1.6, GROUND, "blood", 1.6, 2.4)
    for k in range(8):    # tins rolled over the floor
        r.m.drum("RD_render", 6.4 + 0.5 * np.sin(k * 2.1), -1.0 + 1.6 * np.cos(k * 1.3), GROUND, GROUND + 0.13, 0.05, (RED, BLUE, YELLOW)[k % 3], 6)
    return s, r, [*route[:2], (0.0, 0.0, GROUND), (0.0, -4.7, GROUND), (-3.5, -4.7, GROUND), (-3.5, 0.0, GROUND)], (-11.5, 11.5, -7.4, 18.7), \
        [(-5, 0, 5.4), (0, 0, 5.4), (5, 0, 5.4)], [("Cv_police_car", 5.7, 14.7, 0.4)]


def substation():
    """An electricity substation: three transformers behind a wire fence under steel gantries, one burnt out."""
    s = Site()
    m = s.m
    k, solid, route, top = model(1, 2.4, 2.0, door=(-0.5, 0.5), door_top=2.2, furnished=False, wall="RD_brick", colour=(0.8, 0.76, 0.72), base=tint(70, 72, 72),
                                 window=(0.8, 1.4, 2.2), spacing=2.4, margin=1.2, seed=97, front=[(1.55, 0.8, 1.2, 2.1, "boards")], parapet=0.15)
    hu, hv = -5.4, 3.0    # the switch house, near the gate
    k.picture("substation", 0.0, 2.6, 2.05, 2.6, 0.36)
    graft(m, k, hu, hv)
    s.solid += [(a + hu, b + hu, c + hv, d + hv, e, f) for a, b, c, d, e, f in solid]
    s.pad(-8.4, 8.4, -7.0, 8.0, (1.1, 1.08, 1.0))
    for a, b in (((-8.2, 7.8), (-1.6, 7.8)), ((1.8, 7.8), (8.2, 7.8)), ((-8.2, -6.8), (-8.2, 7.8)), ((8.2, -6.8), (8.2, 7.8)), ((-8.2, -6.8), (8.2, -6.8))):
        s.fence(a, b, 1.1)
    m.both("voltage", 5.0, 1.75, 7.9, 3.0, 0.38)
    s.gate((1.8, 7.7), (2.6, 5.4))
    steel = tint(118, 124, 122)
    for v in (-5.4, 0.4):    # the gantries
        for u in (-7.0, 7.0):
            lattice(m, (u, 0.0, v), (u, 7.6, v), 0.7, steel, 5, 0.1)
            s.stop(u - 0.42, u + 0.42, v - 0.42, v + 0.42, -0.3, 7.6)
        lattice(m, (-7.0, 7.2, v), (7.0, 7.2, v), 0.6, steel, 8, 0.09)
    for i, u in enumerate((-4.4, 0.0, 4.4)):
        burnt = i == 2
        skin = ASH if burnt else tint(104, 116, 112)
        s.block("RD_render", u - 1.5, 0.0, -3.9, u + 1.5, 0.3, -1.1, CONCRETE)
        s.block("RD_render", u - 1.0, 0.3, -3.3, u + 1.0, 2.3, -1.7, skin)
        for side in (-1, 1):    # cooling fins
            for j in range(5):
                m.box("RD_render", u + side * 1.0, 0.6, -3.15 + j * 0.3, u + side * 1.4, 2.0, -3.05 + j * 0.3, skin)
        if burnt:
            m.beam("RD_render", (u + 0.3, 2.2, -2.5), (u + 1.0, 3.4, -1.6), 0.24, ASH, 6)
            s.patch(u, -1.6, 5.4, 6.4, ASH)
        else:
            m.beam("RD_render", (u - 0.9, 2.75, -3.0), (u + 0.9, 2.75, -3.0), 0.5, skin, 6, True)
            for j in (-0.6, 0.0, 0.6):    # bushings and their leads
                for n in range(4):
                    m.drum("RD_render", u + j, -2.1, 2.3 + n * 0.22, 2.44 + n * 0.22, 0.17 - 0.02 * n, tint(112, 66, 48), 6)
                m.beam("RD_render", (u + j, 3.1, -2.1), (u + j * 1.6, 6.9, -5.4), 0.035, DARK, 3)
                m.beam("RD_render", (u + j, 3.1, -2.1), (u + j * 1.6, 6.9, 0.4), 0.035, DARK, 3)
        m.picture("hazard", u, 0.55, -1.68, 1.8, 0.26)
    for i, u in enumerate((-6.0, -2.0, 2.0, 6.0)):    # insulator strings and slack wires
        for v in (-5.4, 0.4):
            m.beam("RD_render", (u, 6.9, v), (u, 5.9, v), 0.16, tint(112, 66, 48), 6)
        if i == 3:    # this one came down
            m.beam("RD_render", (u, 5.9, 0.4), (u + 0.4, 0.1, 1.6), 0.04, DARK, 3)
            m.beam("RD_render", (u + 0.4, 0.1, 1.6), (u - 1.6, 0.07, 3.6), 0.04, DARK, 3)
        else:
            m.beam("RD_render", (u, 5.9, -5.4), (u, 5.4, -2.5), 0.04, DARK, 3)
            m.beam("RD_render", (u, 5.4, -2.5), (u, 5.9, 0.4), 0.04, DARK, 3)
    bag(m, 4.4, 4.4, 0.6, ASH)
    m.picture("blood", 4.7, 0.05, 4.9, 1.3, 1.5, "+y")
    s.block("RD_render", 5.6, 0.0, 2.2, 6.6, 1.6, 2.9, tint(96, 108, 104))
    m.picture("panel", 6.1, 0.95, 2.91, 0.9, 0.7)
    r = Inside()
    r.m.box("RD_render", hu - 2.1, GROUND, hv - 1.72, hu + 1.0, GROUND + 2.0, hv - 1.25, tint(96, 108, 104), "-y")
    for a in (-1.35, 0.25):
        r.m.picture("panel", hu + a, GROUND + 1.25, hv - 1.24, 1.5, 0.95)
    r.stop(hu - 2.1, hu + 1.0, hv - 1.72, hv - 1.25, GROUND, GROUND + 2.0)
    r.table(hu + 1.6, hv - 0.2, GROUND, 0.8, 1.2)
    r.chair(hu + 0.9, hv - 0.1, GROUND, -np.pi / 2)
    r.litter(hu - 1.2, hv + 0.4, GROUND, w=1.4, h=1.0)
    door = [(u + hu, v + hv, y) for u, v, y in route[:2]]
    return s, r, [(-0.2, 7.0, 0.03), (-3.0, 6.0, 0.03), *door, (hu, hv - 0.5, GROUND)], (-8.5, 8.5, -7.1, 8.1), [(hu, hv, 1.7)], []


def waterworks():
    """The water works: a brick pump house with a lantern roof, two round tanks, pipes between."""
    brick = (0.98, 0.78, 0.66)
    m, solid, route, top = model(1, 4.4, 3.4, door=(-0.8, 0.8), door_top=2.4, furnished=False, wall="RD_brick", colour=brick, trim=tint(180, 172, 148), base=tint(60, 72, 84),
                                 window=(1.0, 0.9, 2.5), spacing=2.4, seed=99, front=[(-2.8, 1.3, 0.8, 2.5, "dark"), (2.8, 1.3, 0.8, 2.5, "boards")], parapet=0.02, broken=0.4)
    s = Site(m, solid)
    s.pad(-5.0, 15.0, 3.4, 7.6)
    s.pad(4.4, 15.0, -5.4, 3.4, (1.1, 1.08, 1.0))
    roof = tint(92, 104, 108)
    gable(m, 4.4, 3.4, top + 0.1, 1.5, "RD_sheet", roof, "RD_brick", brick, 0.35)
    for v in (-0.75, 0.75):    # the lantern along the ridge
        m.quad("RD_decor", [(-3.0 * np.sign(v), 4.1, v), (3.0 * np.sign(v), 4.1, v), (3.0 * np.sign(v), 5.3, v), (-3.0 * np.sign(v), 5.3, v)], (1, 1, 1),
               [((192 + 1) / 512, 223 / 512), ((256 - 1) / 512, 223 / 512), ((256 - 1) / 512, 129 / 512), ((192 + 1) / 512, 129 / 512)])
        for u in np.arange(-3.0, 3.1, 1.0):
            m.post("RD_render", u, v, 4.1, 5.3, 0.1, tint(180, 172, 148))
    m.box("RD_brick", -3.0, 4.1, -0.72, 3.0, 5.3, 0.72, brick, "+z -z +y -y")
    gable(m, 3.0, 0.8, 5.3, 0.6, "RD_sheet", roof, "RD_brick", brick, 0.25)
    m.drum("RD_brick", -3.6, -2.4, top, 8.6, 0.55, brick, 8, True, 0.42)    # the old boiler's stack
    m.picture("waterworks", 0.0, 2.84, 3.52, 4.8, 0.5)
    for i, (u, v) in enumerate(((8.0, -1.6), (12.2, 1.4))):    # the tanks
        for y0, y1, rad in ((0.03, 1.5, 2.0), (1.5, 1.65, 2.08)):
            m.drum("RD_render", u, v, y0, y1, rad, CONCRETE if rad == 2.0 else tint(120, 118, 106), 14, False)
        m.drum("RD_render", u, v, 1.3, 1.35, 1.98, (0.05, 0.075, 0.07) if i else (0.1, 0.05, 0.035), 14)
        ring = [(u + 2.0 * np.sin(t), v + 2.0 * np.cos(t)) for t in np.arange(14) * np.pi / 7]
        for j, (a, b) in enumerate(zip(ring, ring[1:] + ring[:1])):
            m.post("RD_render", *a, 1.6, 2.5, 0.05, METAL)
            if j != 3:
                m.beam("RD_render", (a[0], 2.5, a[1]), (b[0], 2.5, b[1]), 0.05, METAL, 3)
        m.beam("RD_render", (u - 2.0, 1.75, v), (u + 2.0, 1.75, v), 0.24, RUST)
        m.drum("RD_render", u, v, 1.35, 2.2, 0.25, RUST, 6)
        s.stop(u - 1.75, u + 1.75, v - 1.75, v + 1.75, -0.3, 1.6)
        s.stop(u - 2.0, u + 2.0, v - 0.8, v + 0.8, -0.3, 1.6)
        s.stop(u - 0.8, u + 0.8, v - 2.0, v + 2.0, -0.3, 1.6)
    bag(m, 8.6, -1.2, 0.8, tint(84, 78, 66))    # in the water, and why nobody should drink it
    m.parts["RD_render"][0][-9:] = [p + (0, 1.2, 0) for p in m.parts["RD_render"][0][-9:]]
    pipe = tint(58, 92, 108)
    for a, b in (((4.4, 0.5, -1.6), (6.0, 0.5, -1.6)), ((8.0, 0.5, 0.4), (8.0, 0.5, 1.6)), ((8.0, 0.5, 1.6), (10.2, 0.5, 1.6)), ((4.4, 0.45, 2.4), (6.4, 0.45, 2.4)), ((6.4, 0.45, 2.4), (6.4, 0.45, 5.4))):
        m.beam("RD_render", a, b, 0.42, pipe, 8, True)
        s.stop(min(a[0], b[0]) - 0.2, max(a[0], b[0]) + 0.2, min(a[2], b[2]) - 0.2, max(a[2], b[2]) + 0.2, -0.3, 0.72)
    for u, v in ((5.3, -1.6), (9.2, 1.6), (6.4, 4.2)):    # valve wheels
        m.post("RD_render", u, v, 0.5, 1.15, 0.08, DARK)
        m.drum("RD_render", u, v, 1.15, 1.2, 0.26, RED, 8)
    m.beam("RD_render", (6.4, 0.45, 5.4), (6.4, -0.2, 5.4), 0.42, pipe, 8)
    s.fence((-4.8, 7.4), (-1.8, 7.4), 0.9, False)
    s.fence((1.8, 7.4), (14.8, 7.4), 0.9, False)
    s.fence((14.8, -5.2), (14.8, 7.4), 0.9, False)
    s.fence((4.6, -5.2), (14.8, -5.2), 0.9, False)
    m.both("boil", 10.0, 1.2, 7.46, 2.6, 0.34)
    s.drums((3.6, 5.2), (4.3, 5.4))
    r = Inside()
    for u in (-2.5, 1.9):    # two pumps on their beds
        r.m.box("RD_render", u - 1.2, GROUND, -1.9, u + 1.2, GROUND + 0.25, -0.7, CONCRETE, "-y")
        r.m.beam("RD_render", (u - 1.0, GROUND + 0.7, -1.3), (u + 0.1, GROUND + 0.7, -1.3), 0.8, tint(62, 96, 78), 8, True)
        r.m.beam("RD_render", (u + 0.1, GROUND + 0.7, -1.3), (u + 0.5, GROUND + 0.7, -1.3), 0.2, METAL, 6)
        r.m.beam("RD_render", (u + 0.5, GROUND + 0.7, -1.3), (u + 0.95, GROUND + 0.7, -1.3), 1.0, pipe, 8, True)
        r.m.beam("RD_render", (u + 0.72, GROUND + 0.9, -1.3), (u + 0.72, GROUND + 2.85, -1.3), 0.3, pipe, 6)
        r.stop(u - 1.2, u + 1.2, -1.9, -0.7, GROUND, GROUND + 1.2)
    r.rack(2.0, -3.15, 4.1, -2.75, GROUND, ["+z"], "goods")
    r.m.box("RD_render", -4.15, GROUND + 0.3, 0.4, -3.95, GROUND + 1.9, 2.8, tint(96, 104, 100))
    r.m.picture("panel", -3.94, GROUND + 1.3, 1.6, 2.2, 1.1, "+x")
    r.table(3.3, 1.8, GROUND)
    r.chair(3.3, 1.1, GROUND)
    r.litter(0.0, 1.4, GROUND)
    r.litter(-1.0, -0.2, GROUND, "blood", 1.2, 1.4)
    return s, r, [*route[:2], (-0.3, 0.0, GROUND), (-0.3, -2.5, GROUND)], (-5.2, 15.2, -5.6, 7.7), [(0, 0, 3.1)], []


CIVIC = {"Svc_police_post": police_post, "Svc_fire_post": fire_post, "Svc_bus_station": bus_station, "Svc_school": school, "Svc_town_hall": town_hall,
         "Svc_post_office": post_office, "Svc_library": library, "Svc_supermarket": supermarket, "Svc_substation": substation, "Svc_waterworks": waterworks}
VEHICLES = {"Cv_police_car": police_car, "Cv_fire_engine": fire_engine, "Cv_bus": bus, "Cv_bus_burnt": lambda m: bus(m, burnt=True)}
# what the island must have however the towns lie; the rest is left out where it does not fit
LEAST = {"Svc_police": 3, "Svc_police_post": 2, "Svc_fire": 2, "Svc_fire_post": 2, "Svc_bus_station": 1, "Svc_school": 2, "Svc_town_hall": 1,
         "Svc_post_office": 2, "Svc_library": 1, "Svc_supermarket": 2, "Svc_substation": 1, "Svc_waterworks": 1}


# --- setting them down --------------------------------------------------------------------------

def wanted():
    """(kind, place, needed), the largest settlement first. Cities have 60 shares of the buildings or
    more, towns 25, villages 10; anything smaller is a farm or a crossing and gets none."""
    order = sorted(PLACES, key=lambda n: -PLACES[n][2])
    out, villages = [], 0
    for rank, name in enumerate(order):
        (px, py), angle, share = PLACES[name]
        c, a = np.asarray(concept.world((px, py)), float), np.radians(angle)
        side, away = np.array((np.cos(a), np.sin(a))), np.array((-np.sin(a), np.cos(a)))    # along the main street, and across
        kinds = []
        if rank == 0:
            kinds += [("town_hall", c), ("bus_station", c + side * 90), ("fire", c - side * 170)]
        if share >= 60:
            kinds += [("school", c - away * 80), ("post_office", c + side * 40), ("library", c - side * 60), ("supermarket", c + side * 200),
                      ("substation", c + away * 230), ("waterworks", c - away * 240)]
        elif share >= 25:
            kinds += [("police", c), ("fire_post", c + side * 80), ("post_office", c - side * 40), ("school", c - away * 60)]
        elif share >= 10:
            kinds.append((("police_post", "fire_post")[villages % 2], c))
            if share >= 16:
                kinds.append(("post_office", c + side * 40))
            villages += 1
        out += [("Svc_" + kind, place, False) for kind, place in kinds]
    return out


def town_ways(place):
    """Square to the streets of the nearest settlement; else any way round, but rather not."""
    angle = min(PLACES.values(), key=lambda p: np.hypot(*(np.asarray(concept.world(p[0])) - place)))[1]
    return [(np.arctan2(np.cos(a), np.sin(a)), 0.0) for a in np.radians(angle) + np.arange(4) * np.pi / 2] + [(yaw, 40.0) for yaw, _ in ROUND]


def main():
    island = Island()
    if any(r[1] in CIVIC for r in island.rows[1:]):
        raise SystemExit("civic buildings already placed; run the chain from rework_map.py first")
    kinds = {}
    for name, make in CIVIC.items():
        s, r, route, plot, rooms, parked = make()
        s.m.write(island.kit, name)
        r.m.write(island.kit, "Int_" + name)
        kinds[name] = (s.solid + r.solid, route, plot, rooms, parked)
        print(f"{name}: {s.m.triangles()} triangles and {r.m.triangles()} inside, {len(kinds[name][0])} colliders")
    for name in ("Svc_police", "Svc_fire"):    # the kit has these from add_services.py
        make, (v, half) = KINDS[name]
        _, solid, route, plot, inside_ = make()
        kinds[name] = (solid + inside_.solid, route, plot, [(0.0, v, half)],
                       [("Cv_police_car", -3.0, 5.9, np.pi)] if name == "Svc_police" else [("Cv_fire_engine", -4.7, 9.3, 0.06)])
    vehicles = {}
    for name, make in VEHICLES.items():
        m, vehicles[name] = made(make)
        m.write(island.kit, name)

    # everything that stands but the small houses, which may go; and the power lines
    houses = set(kit_bounds())
    extents = {}
    taken = island.taken
    for r in island.rows[1:]:
        if (r[0] == "B" and r[1] not in houses and not r[1].startswith("Int_")) or r[1] == "Tpl_pole_span" or (r[0] == "P" and r[1] in ("Lm_quarry", "Lm_lumber")):
            box = extents.setdefault(r[1], island.extent(r[1]))
            taken.append(corners(float(r[2]), float(r[4]), float(r[5]), box, 0.3))
    placed = find_plots(wanted(), {k: v[2] for k, v in kinds.items()}, {k: [v[1][0][:2], (v[1][0][0], v[1][0][1] - 1)] for k, v in kinds.items()},
                        island.rows, taken, 0.3, 30.0, town_ways, (2.0, 5.0, 8.0))
    before = len(island.rows)
    rows, solids, rooms, routes = clear_plots(placed, island.rows, [island.solid_head] + island.solids, read_csv(INTERIORS), read_csv(ROUTES))
    print(f"cleared {before - len(rows)} instances, {sum(len(p[6]) for p in placed)} of them houses")
    put = lambda name, x, y, z, yaw: rows.append(["B", name, f"{x:.3f}", f"{y:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + ["1.000"] * 3)
    for kind, x, y, z, yaw, _, _ in placed:
        solid, route, _, squares, parked = kinds[kind]
        put(kind, x, y, z, yaw)
        put("Int_" + kind, x, y, z, yaw)
        for b in solid:
            solids.append(solid_row((x, y, z, yaw), *b) if len(b) == 6 else turned_row(x, y, z, yaw, *b))
        for u, v, half in squares:
            rx, rz = to_world(x, z, yaw, u, v)
            rooms.append([f"{rx:.2f}", f"{rz:.2f}", f"{half:.2f}"])
        routes.append([kind, f"{x:.3f}", f"{z:.3f}", f"{yaw:.4f}"] + [f"{c:.3f}" for p in route for c in p])
        for name, u, v, turn in parked:
            px, pz = to_world(x, z, yaw, u, v)
            put(name, px, y + 0.03, pz, yaw + turn)
            solids += [solid_row((px, y + 0.03, pz, yaw + turn), *b) for b in vehicles[name]]

    save_instances(rows)
    write_csv(SOLIDS, solids)
    write_csv(INTERIORS, rooms)
    write_csv(ROUTES, routes)
    compact(island.kit)
    island.kit.save(KIT)
    names = [r[1] for r in rows[1:]]
    count = {k: names.count(k) for k in kinds}
    print(count)
    short = {k: (count[k], n) for k, n in LEAST.items() if count[k] < n}
    assert not short, f"too few: {short}"


def turned_row(x, y, z, yaw, u, v, turn, u0, u1, v0, v1, base, top):
    """The collider of a thing set down at (u, v, turn) in a building's frame."""
    wx, wz = to_world(x, z, yaw, u, v)
    return solid_row((float(wx), y, float(wz), yaw + turn), u0, u1, v0, v1, base, top)


if __name__ == "__main__":
    main()
