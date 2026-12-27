#!/usr/bin/env python3
"""The five river bridges: what holds up the road, and what stops you falling off it.

    python tools/bridges.py

Run after world_scenes.py (which clears the ground it uses) and before world_variants.py.
`rework_map.py` lays the road flat over the river on boxes (`map_decks.csv`); this builds the
bridge round each run of them: girders and deck underneath, piers down into the riverbed, an
abutment on each bank and railings. The longest is a steel truss, the rest are concrete. A bridge
follows its road, bends included. It is one `Br_` model with its own colliders.
"""
import numpy as np

from add_blocks import save_instances
from add_landmarks import Island
from fix_buildings import KIT, SOLIDS, TERRAIN, read_csv, write_csv
from glb_edit import compact
from world_kit import DARK, METAL, Model, tint
from world_landmarks import CONCRETE, RUST

DECK, ROAD = 2.2, 4.0       # the deck's top, and half the road's width
UNDER = 1.75                # underside of the deck plate
GIRDER = 0.95               # underside of the edge girders: a swimmer passes, a wader ducks
EDGE = 0.36                 # how thick a girder and its railing are
RAIL = 3.3                  # top of the railing, 1.1 m over the deck
TOP = 8.0                   # the truss's upper chord: a van passes under with room to spare
STEEL = tint(70, 80, 76)
MOST = 500                  # triangles per 4 m of bridge


class Line:
    """A bridge's middle line: points about 4 m apart, with the way along and across at each."""

    def __init__(self, pieces):
        half = pieces[:, 2] - 0.3    # rework_map.py lets the pieces overlap by this much
        along = np.c_[np.cos(pieces[:, 4]), np.sin(pieces[:, 4])]
        self.at = np.r_[pieces[:, :2] - along * half[:, None], pieces[-1:, :2] + along[-1:] * half[-1]]
        d = np.gradient(self.at, axis=0)
        self.along = d / np.linalg.norm(d, axis=1, keepdims=True)
        self.across = np.c_[self.along[:, 1], -self.along[:, 0]]    # +x of a thing turned to `yaw`
        self.length = np.linalg.norm(np.diff(self.at, axis=0), axis=1).sum()
        self.middle = self.at.mean(0)

    def point(self, i, off, y):
        x, z = self.at[i] + self.across[i] * off - self.middle
        return np.array((x, y, z))

    def yaw(self, i):
        return float(np.arctan2(*self.along[i]))


def runs(decks):
    """The deck pieces as rows end to end."""
    out = [[decks[0]]]
    for a, b in zip(decks, decks[1:]):
        if np.hypot(*(b - a)[:2]) < 4.6:
            out[-1].append(b)
        else:
            out.append([b])
    return [np.array(r) for r in out]


def sweep(m, line, i, shape, colour, mat="RD_render"):
    """The sides of a bar with cross-section `shape` ((off, y) corners, counter-clockwise) between
    points `i` and `i + 1`."""
    for (o0, y0), (o1, y1) in zip(shape, shape[1:] + shape[:1]):
        q = [line.point(i, o0, y0), line.point(i + 1, o0, y0), line.point(i + 1, o1, y1), line.point(i, o1, y1)]
        out = np.append(line.across[i] * (y1 - y0), -(o1 - o0))[[0, 2, 1]]
        m.quad(mat, q if np.dot(np.cross(q[2] - q[0], q[3] - q[1]), out) > 0 else q[::-1], colour)


def bar(o0, y0, o1, y1):
    o0, o1 = sorted((o0, o1))
    return [(o0, y0), (o1, y0), (o1, y1), (o0, y1)]


def rail_rows(solids, line, keep, side):
    """The colliders of one side: as few long boxes as the bend allows, from the girder to the rail."""
    off, i, n = side * (ROAD + EDGE / 2), 0, len(keep)
    while i < n:
        if not keep[i]:
            i += 1
            continue
        j = i + 1
        while j < n and keep[j]:
            a, b = (line.at[k] + line.across[k] * off for k in (i, j + 1))
            d = (b - a) / np.linalg.norm(b - a)
            inner = [line.at[k] + line.across[k] * off - a for k in range(i, j + 2)]
            if max(abs(p[0] * d[1] - p[1] * d[0]) for p in inner) > 0.06:
                break
            j += 1
        a, b = (line.at[k] + line.across[k] * off for k in (i, j))
        solids.append(((a + b) / 2, (np.linalg.norm(b - a) / 2 + 0.1, EDGE / 2), np.arctan2(*(b - a)[::-1]), GIRDER, RAIL))
        i = j


def build(line, ground, clear, steel):
    """The model (in world axes, round the line's middle) and its colliders."""
    m, solids = Model(ground=False), []
    rng = np.random.default_rng(int(line.length * 10))
    n = len(line.at) - 1
    keep = {s: [clear(line.at[i] + line.across[i] * s * (ROAD + EDGE)) and clear(line.at[i + 1] + line.across[i + 1] * s * (ROAD + EDGE))
                for i in range(n)] for s in (-1, 1)}
    if steel and not (keep[-1][0] and keep[1][0]) and (keep[-1][-1] and keep[1][-1]):
        line.at = line.at[::-1]
        line.along = -line.along[::-1]
        line.across = -line.across[::-1]
        keep = {s: [clear(line.at[i] + line.across[i] * s * (ROAD + EDGE)) and clear(line.at[i + 1] + line.across[i + 1] * s * (ROAD + EDGE))
                    for i in range(n)] for s in (-1, 1)}
    last = 0    # the truss stands where both sides are free of other roads
    while last < n and keep[-1][last] and keep[1][last]:
        last += 1
    truss = range(last) if steel else range(0)
    assert not steel or last * 4 > line.length * 0.85, "a road cuts the truss short"
    worn = lambda colour: tuple(np.array(colour) * rng.uniform(0.62, 0.9))
    paint = lambda: worn(RUST if rng.random() < 0.3 else STEEL)
    pole = lambda i, off, y0, y1, size, colour: m.beam("RD_render", line.point(i, off, y0), line.point(i, off, y1), size, colour)

    for i in range(n):
        in_truss = i in truss
        m.quad("RD_render", [line.point(i, -ROAD, UNDER), line.point(i + 1, -ROAD, UNDER), line.point(i + 1, ROAD, UNDER), line.point(i, ROAD, UNDER)][::-1],
               worn((0.34, 0.33, 0.31)))
        with m.at(*line.point(i, 0, 0), line.yaw(i)):    # a beam across, girder to girder
            m.box("RD_render", -ROAD, 1.35, -0.16, ROAD, UNDER, 0.16, paint() if in_truss else worn((0.4, 0.39, 0.37)), "+y +x -x")
        for s in (-1, 1):
            if not keep[s][i]:
                continue
            if in_truss:
                sweep(m, line, i, bar(s * ROAD, GIRDER, s * (ROAD + EDGE), DECK + 0.3), paint())
                for y in (2.85, RAIL - 0.05):
                    sweep(m, line, i, bar(s * (ROAD + 0.02), y, s * (ROAD + 0.1), y + 0.08), worn(METAL))
                continue
            sweep(m, line, i, bar(s * (ROAD - 0.02), GIRDER, s * (ROAD + EDGE), DECK + 0.32), worn(CONCRETE))
            sweep(m, line, i, bar(s * (ROAD + 0.06), RAIL - 0.17, s * (ROAD + 0.3), RAIL), worn(CONCRETE))
            sweep(m, line, i, bar(s * (ROAD + 0.14), 2.78, s * (ROAD + 0.21), 2.85), worn(RUST))
            for f in (0.25, 0.75):
                p = line.point(i, s * (ROAD + 0.18), 0) * (1 - f) + line.point(i + 1, s * (ROAD + 0.18), 0) * f
                with m.at(*p, line.yaw(i)):
                    m.box("RD_render", -0.1, DECK + 0.3, -0.12, 0.1, RAIL - 0.16, 0.12, worn(CONCRETE), "-y +y")
    # a plain parapet over the last metres before a side road
    for s in (-1, 1):
        edge = [line.at[i] + line.across[i] * s * (ROAD + EDGE / 2) for i in range(n + 1)]
        for i in range(n):
            for a, b in ((edge[i], edge[i + 1]), (edge[i + 1], edge[i])):
                reach = next((t for t in np.arange(0, 1, 0.05) if not clear(a + (b - a) * t)), 1.0) - 0.05
                if keep[s][i] or reach < 0.1:
                    continue
                b, d = a + (b - a) * reach, b - a
                turn, (x, z) = np.arctan2(*d), (a + b) / 2 - line.middle
                half = np.linalg.norm(b - a) / 2
                with m.at(x, 0, z, turn):
                    m.box("RD_render", -EDGE / 2, GIRDER, -half, EDGE / 2, RAIL, half, worn(CONCRETE))
                solids.append(((a + b) / 2, (half, EDGE / 2), np.pi / 2 - turn, GIRDER, RAIL))
    # a pillar where a railing starts and stops
    for s in (-1, 1):
        for i in range(n + 1):
            if (i > 0 and keep[s][i - 1]) != (i < n and keep[s][i]):
                inside = 0.35 if i < n and keep[s][i] else -0.35
                with m.at(*(line.point(i, s * (ROAD + EDGE / 2 + 0.02), 0) + np.array((line.along[i][0], 0, line.along[i][1])) * inside), line.yaw(i)):
                    m.box("RD_render", -0.24, GIRDER - 0.05, -0.36, 0.24, RAIL + 0.3, 0.36, worn(CONCRETE))
                    m.picture("hazard", 0.0, RAIL - 0.35, -0.37 if inside > 0 else 0.37, 0.42, 0.7, "-z" if inside > 0 else "+z")

    if steel:
        chord, end = ROAD + EDGE / 2, last
        for s in (-1, 1):
            high = [line.point(i, s * chord, TOP) for i in range(end + 1)]
            low = [line.point(i, s * chord, DECK + 0.1) for i in range(end + 1)]
            m.beam("RD_render", low[0], high[1], 0.36, paint())
            m.beam("RD_render", low[end], high[end - 1], 0.36, paint())
            for i in range(1, end):
                pole(i, s * chord, DECK, TOP, 0.26, paint())
                solids.append((line.at[i] + line.across[i] * s * chord, (0.13, 0.13), np.pi / 2 - line.yaw(i), RAIL, TOP))
                if i < end - 1:
                    m.beam("RD_render", high[i], high[i + 1], 0.36, paint())
                    a, b = (high[i], low[i + 1]) if i < end / 2 - 0.5 else (low[i], high[i + 1])    # leaning to the middle
                    m.beam("RD_render", a, b, 0.17, paint())
                for y in (DECK + 0.35, TOP - 0.1):    # plates over the joints
                    with m.at(*line.point(i, s * (chord + 0.2), y), line.yaw(i)):
                        m.box("RD_render", -0.02, -0.38, -0.5, 0.02, 0.38, 0.5, worn(STEEL), "-x" if s > 0 else "+x")
        for i in range(1, end):
            m.beam("RD_render", line.point(i, -chord, TOP), line.point(i, chord, TOP), 0.2, paint())
            if i < end - 1:
                m.beam("RD_render", line.point(i, -chord, TOP), line.point(i + 1, chord, TOP), 0.1, paint())
                m.beam("RD_render", line.point(i, chord, TOP), line.point(i + 1, -chord, TOP), 0.1, paint())
        for i in (1, end - 1):    # the portals a driver sees first
            m.beam("RD_render", line.point(i, -chord, TOP - 1.2), line.point(i, chord, TOP - 1.2), 0.22, paint())
            for k in range(6):
                a, b = (-1 + k / 3) * chord, (-1 + (k + 1) / 3) * chord
                y = (TOP - 1.2, TOP) if k % 2 else (TOP, TOP - 1.2)
                m.beam("RD_render", line.point(i, a, y[0]), line.point(i, b, y[1]), 0.1, paint())

    # --- down to the riverbed and into the banks
    bed = lambda i, off: float(ground(*(line.at[i] + line.across[i] * off)))
    step = 5 if steel else 3
    first = (n % step) // 2 or step
    for i in range(first, n, step):
        foot = min(bed(i, o) for o in (-3.4, 0.0, 3.4)) - 0.6
        if foot > 0.3:
            continue    # the bank is right under the deck here
        with m.at(*line.point(i, 0, 0), line.yaw(i)):
            m.box("RD_render", -ROAD, 1.0, -0.5, ROAD, 1.4, 0.5, worn(CONCRETE), "+x -x")
            colour, wet = worn(CONCRETE), worn((0.3, 0.31, 0.28))
            if steel:    # a wall of masonry, pointed against the stream
                for y0, y1, c in ((foot, 0.35, wet), (0.35, 1.0, colour)):
                    ring = [(-3.7, 0), (-3.1, 0.55), (3.1, 0.55), (3.7, 0), (3.1, -0.55), (-3.1, -0.55)]
                    for (a, b), (c0, d) in zip(ring, ring[1:] + ring[:1]):
                        m.quad("RD_render", [(a, y0, b), (c0, y0, d), (c0, y1, d), (a, y1, b)], c)
            else:
                for u in (-2.9, 0.0, 2.9):
                    m.drum("RD_render", u, 0.0, foot, 0.35, 0.46, wet, 8, cap=False)
                    m.drum("RD_render", u, 0.0, 0.35, 1.0, 0.46, colour, 8, cap=False)
        yaw = np.pi / 2 - line.yaw(i)
        for u, half in ([(0.0, 3.4)] if steel else [(-2.9, 0.42), (0.0, 0.42), (2.9, 0.42)]):
            solids.append((line.at[i] + line.across[i] * u, (0.5 if steel else 0.42, half), yaw, foot, 1.4))
        solids.append((line.at[i], (0.5, ROAD), yaw, 1.0, 1.4))
    for i, inside in ((0, 0.6), (n, -0.6)):
        foot = min(bed(i, o) for o in np.linspace(-4.4, 4.4, 9)) - 0.8
        with m.at(*(line.point(i, 0, 0) + np.array((line.along[i][0], 0, line.along[i][1])) * inside), line.yaw(i)):
            m.box("RD_render", -ROAD - EDGE - 0.06, foot, -0.6, ROAD + EDGE + 0.06, UNDER + 0.03, 0.6, worn(CONCRETE), "-y")
        solids.append((line.at[i] + line.along[i] * inside, (0.6, ROAD + EDGE), np.pi / 2 - line.yaw(i), foot, UNDER))
    for s in (-1, 1):
        rail_rows(solids, line, keep[s], s)
    return m, solids


def main():
    island = Island()
    if any(r[1].startswith("Br_") for r in island.rows[1:]):
        raise SystemExit("bridges already built; run the chain from rework_map.py first")
    decks = np.array([[float(v) for v in r] for r in read_csv(TERRAIN / "map_decks.csv")[1:]])
    rows = runs(decks)
    river = [k for k, r in enumerate(rows) if island.ground(r[:, 0], r[:, 1]).min() < 0]
    assert len(river) >= 5, f"only {len(river)} bridges over water"
    lines = {k: Line(rows[k]) for k in river}
    longest = max(river, key=lambda k: lines[k].length)
    for k in sorted(river, key=lambda k: -lines[k].length):
        line = lines[k]
        others = np.concatenate([r for j, r in enumerate(rows) if j != k])

        def clear(p):
            """No other road over the river runs through here."""
            d = p - others[:, :2]
            c, s = np.cos(others[:, 4]), np.sin(others[:, 4])
            return not ((np.abs(d[:, 0] * c + d[:, 1] * s) < others[:, 2] + 0.4) & (np.abs(d[:, 1] * c - d[:, 0] * s) < others[:, 3] + 0.4)).any()

        m, solids = build(line, island.ground, clear, k == longest)
        x, z = line.middle
        name = f"Br_{x:.0f}_{z:.0f}"
        m.write(island.kit, name)
        island.rows.append(["B", name, f"{x:.3f}", "0.000", f"{z:.3f}", "0.0000", "1.000", "1.000", "1.000"])
        for (cx, cz), (hx, hz), yaw, base, top in solids:
            island.solids.append([f"{cx:.3f}", f"{cz:.3f}", f"{hx:.3f}", f"{hz:.3f}", f"{yaw:.4f}", f"{base:.3f}", f"{top - base:.3f}"])
        dense = m.triangles() / (line.length / 4)
        print(f"{name}: {line.length:.0f} m of {'steel' if k == longest else 'concrete'}, {m.triangles()} triangles ({dense:.0f} per 4 m), {len(solids)} colliders")
        assert dense <= MOST, "too heavy"
        # what a scene left on the deck must not stick out through the railing
        for r in island.rows[1:]:
            if r[1].startswith("Sc_") and np.hypot(float(r[2]) - x, float(r[4]) - z) < line.length:
                node = island.kit.doc["nodes"][island.kit.node(r[1])]
                p = np.concatenate([island.kit.primitive_arrays(q)[0]["POSITION"] for q in island.kit.doc["meshes"][node["mesh"]]["primitives"]])
                c, s = np.cos(float(r[5])), np.sin(float(r[5]))
                wx, wz = p[:, 0] * c + p[:, 2] * s + float(r[2]), -p[:, 0] * s + p[:, 2] * c + float(r[4])
                near = np.hypot(wx[:, None] - line.at[:, 0], wz[:, None] - line.at[:, 1]).argmin(1)
                off = ((np.c_[wx, wz] - line.at[near]) * line.across[near]).sum(1)
                here = (near > 0) & (near < len(line.at) - 1)
                if not here.any():
                    continue    # it stands on the road beyond the bridge
                worst = off[here][np.abs(off[here]).argmax()]
                if 0 < abs(worst) - (ROAD - 0.02) < 0.1:    # a touch too wide where the bridge bends: move it off the railing
                    push = -np.sign(worst) * (abs(worst) - (ROAD - 0.02) + 0.01)
                    move = line.across[np.hypot(*(line.at - (float(r[2]), float(r[4]))).T).argmin()] * push
                    r[2], r[4] = f"{float(r[2]) + move[0]:.3f}", f"{float(r[4]) + move[1]:.3f}"
                    off = off + push
                far = here & (np.abs(off) > ROAD - 0.02)
                print(f"  {r[1]} reaches {off[here].min():.2f} to {off[here].max():.2f} m from the middle; {far.sum()} corners past the railing",
                      sorted({(round(float(a)), round(float(b))) for a, b in p[far][:, (0, 2)]}))
                assert not far.any(), f"{r[1]} pokes through the railing"
    save_instances(island.rows)
    write_csv(SOLIDS, [island.solid_head] + island.solids)
    compact(island.kit)
    island.kit.save(KIT)


if __name__ == "__main__":
    main()
