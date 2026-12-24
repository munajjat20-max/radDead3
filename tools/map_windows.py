"""Writes `terrain/map_windows.csv`: one box per window on the map, which bullets pass through.

The boxes come from the panes (material "Glass") of the building meshes in the kit, placed by
`map_instances.csv`, in the same columns as `map_solids.csv`. Only shots read them: walls still
stop bodies and thrown things. Also writes `terrain/map_brick.csv`: the footprints of the brick
buildings, so a shot into one throws brick chips. Run again after the buildings or their places
change.
"""
import numpy as np

from fix_buildings import INSTANCES, KIT, TERRAIN, read_csv, solid_row, write_csv
from glb_edit import Glb

WINDOWS = TERRAIN / "map_windows.csv"
BRICK = TERRAIN / "map_brick.csv"
# A brick footprint reaches this far past the walls, so a hit on the wall's face is inside it.
SKIN = 0.25
# How far the box reaches either side of a pane, to take in the whole wall behind it.
DEPTH = 0.35
# Pieces of glass this close together are one window (broken panes).
GAP = 0.15


def merge(boxes):
    """Joins boxes (min, max) that touch or nearly touch."""
    out = []
    for low, high in boxes:
        while True:
            hit = next((i for i, (a, b) in enumerate(out) if np.all(low <= b + GAP) and np.all(a <= high + GAP)), None)
            if hit is None:
                break
            a, b = out.pop(hit)
            low, high = np.minimum(low, a), np.maximum(high, b)
        out.append((low, high))
    return out


def openings(kit, name):
    """The windows of one building mesh, in its own frame."""
    glass = {i for i, m in enumerate(kit.doc["materials"]) if m.get("name") == "Glass"}
    node = kit.doc["nodes"][kit.node(name)]
    boxes = []
    for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
        if prim.get("material") not in glass:
            continue
        attrs, tris = kit.primitive_arrays(prim)
        points = attrs["POSITION"][tris].astype(float)
        boxes += [(p.min(0), p.max(0)) for p in points]
    return merge(boxes)


def brick_box(kit, name):
    """(low, high) of a building with brick walls, else None."""
    names = [m.get("name", "") for m in kit.doc["materials"]]
    node = kit.doc["nodes"][kit.node(name)]
    area, every = {}, []
    for prim in kit.doc["meshes"][node["mesh"]]["primitives"]:
        attrs, tris = kit.primitive_arrays(prim)
        p = attrs["POSITION"][tris].astype(float)
        every.append(p.reshape(-1, 3))
        normal = np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])
        size = np.linalg.norm(normal, axis=1)
        upright = np.abs(normal[:, 1]) < 0.5 * size
        key = names[prim.get("material", 0)]
        area[key] = area.get(key, 0.0) + size[upright].sum()
    # the hand-made blocks have rendered inside walls, so brick outside is about a third of the whole
    if sum(a for k, a in area.items() if "brick" in k.lower()) < 0.33 * sum(area.values()):
        return None
    every = np.concatenate(every)
    return every.min(0), every.max(0)


def window_row(inst, low, high):
    """The collider row for one window: its pane, made DEPTH deep either way through the wall."""
    low, high = low.copy(), high.copy()
    thin = 0 if high[0] - low[0] < high[2] - low[2] else 2
    middle = (low[thin] + high[thin]) / 2
    low[thin], high[thin] = middle - DEPTH, middle + DEPTH
    return solid_row(inst, low[0], high[0], low[2], high[2], low[1], high[1])


def main():
    a, b = merge([(np.zeros(3), np.ones(3)), (np.array([1.1, 0, 0]), np.array([2, 1, 1]))])[0]
    assert a[0] == 0 and b[0] == 2, "merge"
    assert len(merge([(np.zeros(3), np.ones(3)), (np.array([2.0, 0, 0]), np.array([3.0, 1, 1]))])) == 2, "merge"

    kit = Glb(KIT)
    names = {n.get("name") for n in kit.doc["nodes"] if "mesh" in n}
    found, out, bricks, brick = {}, [], {}, []
    for row in read_csv(INSTANCES)[1:]:
        name = row[1]
        if row[0] != "B" or name not in names:
            continue
        if name not in found:
            found[name] = openings(kit, name)
            bricks[name] = brick_box(kit, name)
        inst = tuple(float(v) for v in row[2:6])
        out += [window_row(inst, low, high) for low, high in found[name]]
        if bricks[name]:
            low, high = bricks[name]
            brick.append(solid_row(inst, low[0] - SKIN, high[0] + SKIN, low[2] - SKIN, high[2] + SKIN,
                                   low[1], high[1]))
    write_csv(BRICK, [["cx", "cz", "hx", "hz", "yaw", "base", "height"]] + brick)
    print(f"brick buildings: {len(brick)} ({', '.join(sorted(n for n, b in bricks.items() if b))})")
    write_csv(WINDOWS, [["cx", "cz", "hx", "hz", "yaw", "base", "height"]] + out)
    for name, boxes in sorted(found.items()):
        if boxes:
            sizes = np.array([(max(h[0] - l[0], h[2] - l[2]), h[1] - l[1]) for l, h in boxes])
            print(f"{name}: {len(boxes)} windows, width {sizes[:, 0].min():.2f}..{sizes[:, 0].max():.2f}, "
                  f"height {sizes[:, 1].min():.2f}..{sizes[:, 1].max():.2f}")
    print(f"wrote {len(out)} windows")


if __name__ == "__main__":
    main()
