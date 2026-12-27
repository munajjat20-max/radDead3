"""The contract between the interior makers, the checks (`check.py`) and `tools/furnish.py`.

A maker module has `areas()`, which returns `Area`s. Everything is in the building's own frame:
metres, u right, y up, v toward the front door, colliders as (u0, u1, v0, v1, base, top).
"""
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from add_civic import Inside    # noqa: E402  walls with doorways, tables, racks, beds, bars, lockers

PROPS = Path(__file__).resolve().parents[1] / "map_export" / "props"    # cleaned downloads, one .npz each


@dataclass
class Space:
    """A room (or a yard) to measure: its floor rectangle and height. `hall`: 25 m2 may be bare, not 9."""
    name: str
    u0: float
    u1: float
    v0: float
    v1: float
    y: float
    hall: bool = False


@dataclass
class Area:
    """One node for the map kit. With `host`, it goes into every building of that kit kind (`~b`, `~c`
    looks too); otherwise it stands at each (u, v, yaw) of `spots`, on the ground of the prison yard."""
    node: str                       # Int_... for what is inside, Pr_... for things in the open
    model: object                   # world_kit.Model
    solid: list                     # its colliders
    host: str = ""
    spots: list = field(default_factory=list)
    cat: str = "B"                  # B: instanced, drawn far; P: small things, merged, drawn to 150 m
    spaces: list = field(default_factory=list)
    shell: list = field(default_factory=list)     # the host's own colliders, for the checks only
    starts: list = field(default_factory=list)    # (u, v, y) where one comes in: the door, each stair head
    marks: list = field(default_factory=list)     # (u0, u1, v0, v1, y): drawn things without a collider
    built: set = field(default_factory=set)       # which of `solid` are walls or bars, not furniture
    looks: str = ""                 # areas of one host with different `looks` take turns, house by house
    rooms: list = field(default_factory=list)     # (u, v, half) squares under a roof (rain, echo), for `spots`
    route: list = field(default_factory=list)     # (u, v, floor) a walk from outside through it, for `spots`


class Furnish(Inside):
    """`Inside` that also remembers what has no collider (chairs, litter, stains), for the coverage check."""

    def __init__(self):
        super().__init__()
        self.marks, self.built = [], set()

    def _built(self, make, *args, **kw):
        n = len(self.solid)
        make(*args, **kw)
        self.built |= set(range(n, len(self.solid)))

    def wall(self, *args, **kw):
        self._built(super().wall, *args, **kw)

    def bars(self, *args, **kw):
        self._built(super().bars, *args, **kw)

    def mark(self, u, v, y, half=0.25):
        self.marks.append((u - half, u + half, v - half, v + half, y))

    def chair(self, u, v, y, yaw=0.0, **kw):
        super().chair(u, v, y, yaw, **kw)
        self.mark(u, v, y)

    def mesh(self, name, u, y, v, yaw=0.0, scale=1.0, tone=(1, 1, 1), stop=True):
        """A downloaded model from `PROPS` (origin at the middle of its foot), coloured by its corners.
        Its collider is the turned model's upright box."""
        with np.load(PROPS / f"{name}.npz") as f:
            tris, tones = f["pos"] * scale, f["colour"] * np.asarray(tone, float)    # (n, 3, 3) both
        with self.m.at(u, y, v, yaw):
            triangles(self.m, tris, tones)
        c, s = np.cos(yaw), np.sin(yaw)
        flat = tris.reshape(-1, 3)
        p, q = u + flat[:, 0] * c + flat[:, 2] * s, v - flat[:, 0] * s + flat[:, 2] * c
        box = (float(p.min()), float(p.max()), float(q.min()), float(q.max()))
        if stop:
            self.stop(*box, y, y + float(flat[:, 1].max()))
        else:
            self.marks.append((*box, y))


def triangles(m, pos, tones, mat="RD_render"):
    """Adds loose triangles to a `Model`, turned and moved like its quads."""
    pos = np.asarray(pos, float)
    n = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
    size = np.linalg.norm(n, axis=1)
    pos, tones, n = pos[size > 1e-9], np.asarray(tones, float)[size > 1e-9], (n / np.maximum(size, 1e-9)[:, None])[size > 1e-9]
    for p, t, k in zip(pos, tones, n):
        axis = int(np.argmax(np.abs(k)))
        a, b = {0: (2, 1), 1: (0, 2), 2: (0, 1)}[axis]
        # a quad whose last corner repeats: the kit's writer keeps one layout for everything
        corners, colours = p[[0, 1, 2, 2]], t[[0, 1, 2, 2]]
        uv = np.c_[corners[:, a], -corners[:, b]] * 0.2
        for u, y, v, yaw in reversed(m.moves):
            c, s = np.cos(yaw), np.sin(yaw)
            turn = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
            corners, k = corners @ turn.T + (u, y, v), turn @ k
        part = m.parts.setdefault(mat, ([], [], [], [], []))
        base = 4 * len(part[0])
        for store, values in zip(part, (corners, np.tile(k, (4, 1)), uv, np.c_[colours, np.ones(4)])):
            store.append(values)
        part[4].append((base, base + 1, base + 2))


def join(node, parts, **kw):
    """One `Area` from several `Furnish` parts built by different hands."""
    whole = Furnish()
    for p in parts:
        for mat, stores in p.m.parts.items():
            into = whole.m.parts.setdefault(mat, ([], [], [], [], []))
            base = 4 * len(into[0])
            for k in range(4):
                into[k].extend(stores[k])
            into[4].extend(tuple(i + base for i in t) for t in stores[4])
        whole.built |= {i + len(whole.solid) for i in p.built}
        whole.solid += p.solid
        whole.marks += p.marks
    return Area(node, whole.m, whole.solid, marks=whole.marks, built=whole.built, **kw)
