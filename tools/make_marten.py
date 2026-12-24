#!/usr/bin/env python3
"""Models the Marten 9, the game's own submachine gun (not a copy of any real one).

    python tools/make_marten.py     then     python tools/gun_parts.py     (bakes the soft shading)

Writes `wpn_marten.glb` (body, `part_trigger`, `part_bolt`: the charging handle on its left) and
`wpn_marten_mag.glb`. Gun space: metres, muzzle toward -z, y up, origin at the shooting hand.
The grip and trigger sit where the UMP9's do. Needs numpy and Pillow.
"""
import io

import numpy as np
from PIL import Image

from glb_edit import Glb
from replace_guns import OUT, join, write

# The palette: one texel a colour (sRGB).
COLOURS = {"polymer": (68, 70, 67), "olive": (106, 104, 78), "metal": (92, 96, 102), "steel": (138, 140, 142),
           "black": (36, 37, 40), "worn": (122, 124, 128), "dot": (214, 208, 180), "brass": (150, 118, 62)}


def uv(colour):
    return (list(COLOURS).index(colour) + 0.5) / len(COLOURS), 0.5


def palette():
    out = io.BytesIO()
    Image.fromarray(np.array([list(COLOURS.values())] * 2, np.uint8)).save(out, "PNG")
    return out.getvalue()


def solid(tris, colour):
    """Flat shaded triangles in one colour."""
    pos = np.array(tris, float)
    n = np.cross(pos[:, 1] - pos[:, 0], pos[:, 2] - pos[:, 0])
    size = np.linalg.norm(n, axis=1)
    pos, n = pos[size > 1e-12], n[size > 1e-12] / size[size > 1e-12, None]
    return pos, np.repeat(n[:, None], 3, 1), np.tile(uv(colour), (len(pos), 3, 1)).astype(float)


def loft(rings, colour):
    """A closed skin over convex rings with the same number of corners, one after the other."""
    rings = [np.asarray(r, float) for r in rings]
    middle = np.mean([r.mean(0) for r in rings], axis=0)
    tris = []
    for a, b in zip(rings, rings[1:]):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            tris += [(a[i], a[j], b[j]), (a[i], b[j], b[i])]
    for ring in (rings[0][::-1], rings[-1]):
        tris += [(ring[0], ring[i], ring[i + 1]) for i in range(1, len(ring) - 1)]
    tris = np.array(tris)
    n = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    if ((tris.mean(1) - middle) * n).sum() < 0:  # inside out
        tris = tris[:, ::-1]
    return solid(tris, colour)


def slab(z, x0, x1, y0, y1, cut=0.0):
    """Ring at `z`: a rectangle with its corners cut."""
    c = min(cut, (x1 - x0) / 2.01, (y1 - y0) / 2.01)
    if c <= 0:
        return [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)]
    return [(x0 + c, y0, z), (x1 - c, y0, z), (x1, y0 + c, z), (x1, y1 - c, z),
            (x1 - c, y1, z), (x0 + c, y1, z), (x0, y1 - c, z), (x0, y0 + c, z)]


def block(z0, z1, y0, y1, half, colour, cut=0.0, x=0.0, taper=0.0):
    """A box along the gun with its long edges cut, and its ends drawn in by `taper`."""
    def ring(z, t):
        return slab(z, x - half + t, x + half - t, y0 + t, y1 - t, cut)
    if not taper:
        return loft([ring(z0, 0), ring(z1, 0)], colour)
    return loft([ring(z0, taper), ring(z0 + taper, 0), ring(z1 - taper, 0), ring(z1, taper)], colour)


def tube(z0, z1, y, radius, colour, sides=10):
    a = (np.arange(sides) + 0.5) / sides * 2 * np.pi
    return loft([np.c_[np.cos(a) * radius, y + np.sin(a) * radius, np.full(sides, z)] for z in (z0, z1)], colour)


def side_plate(profile, half, colour, cut=0.003, x=0.0):
    """A plate with outline `profile` (z, y) and its rims cut on both sides (convex outlines)."""
    p = np.array(profile, float)
    m = p.mean(0)
    small = m + (p - m) * (1 - cut / np.abs(p - m).max(0).min())
    ring = lambda q, w: np.c_[np.full(len(q), x + w), q[:, 1], q[:, 0]]
    return loft([ring(small, -half), ring(p, -half + cut), ring(p, half - cut), ring(small, half)], colour)


def bar(a, b, half_x, thick, colour, x=0.0):
    """A straight bar in the side view from (z, y) to (z, y)."""
    a, b = np.array(a, float), np.array(b, float)
    d = (b - a) / np.linalg.norm(b - a)
    n = np.array([-d[1], d[0]]) * thick / 2
    return side_plate([a - n, b - n, b + n, a + n], half_x, colour, cut=min(half_x, thick / 2) * 0.35, x=x)


SIGHT = 0.1460              # height of the line of sight
REAR, FRONT = -0.0100, -0.3380
RING_IN, RING_OUT = 0.0078, 0.0102


def ghost_ring():
    """The rear sight: a round hole to look through, on a foot."""
    sides, depth, out = 14, 0.006, []
    a = np.arange(sides + 1) / sides * 2 * np.pi
    at = lambda r, t, z: (r * np.cos(t), SIGHT + r * np.sin(t), z)
    for t, u in zip(a, a[1:]):
        z0, z1 = REAR, REAR + depth
        ring = [[at(RING_IN, t, z), at(RING_OUT, t, z), at(RING_OUT, u, z), at(RING_IN, u, z)] for z in (z0, z1)]
        out.append(loft(ring, "black"))
    foot = [block(REAR - 0.004, REAR + 0.010, 0.1160, 0.1290, 0.0075, "metal", cut=0.002),
            block(REAR, REAR + 0.006, 0.1280, SIGHT - RING_IN - 0.0006, 0.0034, "black")]
    wings = [block(REAR - 0.002, REAR + 0.008, 0.1180, 0.1420, 0.0011, "metal", x=s * 0.0125) for s in (-1, 1)]
    return join(*out, *foot, *wings)


def front_sight():
    """A post with a pale dot between two ears."""
    z = FRONT
    ears = [side_plate([(z - 0.010, 0.1100), (z + 0.012, 0.1100), (z + 0.006, 0.1540), (z - 0.004, 0.1540)], 0.0012, "metal", 0.0006, x=s * 0.0098)
            for s in (-1, 1)]
    return join(block(z - 0.012, z + 0.014, 0.1050, 0.1170, 0.0110, "metal", cut=0.003), *ears,
                block(z - 0.002, z + 0.002, 0.1160, SIGHT, 0.0015, "black"),
                block(z + 0.0019, z + 0.0026, SIGHT - 0.0030, SIGHT - 0.0006, 0.0011, "dot"))


def body():
    guard = [(-0.128, 0.050), (-0.124, 0.012), (-0.112, 0.004), (-0.062, 0.004), (-0.040, 0.016)]
    return join(
        # Receiver: a narrow upper on a wider lower.
        block(-0.215, 0.062, 0.074, 0.114, 0.0165, "metal", cut=0.007, taper=0.002),
        block(-0.214, 0.061, 0.046, 0.078, 0.0175, "polymer", cut=0.004, taper=0.002),
        block(-0.206, 0.052, 0.1130, 0.1180, 0.0085, "metal", cut=0.0015),                                 # rail
        *[block(z, z + 0.0065, 0.1172, 0.1200, 0.0095, "black") for z in np.arange(-0.200, -0.030, 0.0130)],
        # Shroud with vents, barrel and compensator.
        block(-0.345, -0.213, 0.044, 0.108, 0.0185, "olive", cut=0.009, taper=0.003),
        *[block(z, z + 0.016, 0.0860, 0.0940, 0.0187, "black", cut=0.002) for z in (-0.330, -0.304, -0.278, -0.252)],
        *[block(z, z + 0.0035, 0.0425, 0.0465, 0.0110, "polymer") for z in np.arange(-0.330, -0.225, 0.0105)],   # ribs under it
        block(-0.3480, -0.3340, 0.0340, 0.0620, 0.0130, "polymer", cut=0.004, taper=0.002),               # hand stop
        tube(-0.366, -0.343, 0.0800, 0.0085, "steel"),
        tube(-0.392, -0.362, 0.0800, 0.0118, "metal"),
        *[block(z, z + 0.0045, 0.0880, 0.0922, 0.0060, "black") for z in (-0.3855, -0.3765)],
        tube(-0.3925, -0.3915, 0.0800, 0.0062, "black"),
        # Magazine well, flared, leaning the way the magazine does.
        side_plate([(-0.209, 0.050), (-0.139, 0.050), (-0.1445, 0.016), (-0.2165, 0.012)], 0.0165, "polymer", 0.003),
        side_plate([(-0.2185, 0.0150), (-0.1435, 0.0190), (-0.1440, 0.0120), (-0.2200, 0.0080)], 0.0182, "black", 0.002),
        # Right side: ejection port with the bolt in it. Left side: the handle's slot and the selector.
        block(-0.132, -0.082, 0.0840, 0.1020, 0.0010, "black", x=0.0162),
        block(-0.128, -0.094, 0.0865, 0.0995, 0.0010, "steel", x=0.0166),
        block(-0.214, -0.140, 0.0915, 0.0965, 0.0008, "black", x=-0.0163),
        tube_side(-0.0400, 0.0620, 0.0050, -0.0172, -0.0198, "metal"),
        bar((-0.0400, 0.0620), (-0.0560, 0.0660), 0.0010, 0.0045, "worn", x=-0.0200),
        *[tube_side(z, y, 0.0026, s * 0.0170, s * 0.0182, "worn") for z, y in ((-0.112, 0.0560), (0.040, 0.0560), (0.040, 0.0700)) for s in (-1, 1)],
        # Grip with side panels, and a hump that keeps the hand high.
        side_plate([(-0.055, 0.050), (-0.010, 0.050), (0.004, 0.012), (0.018, -0.050), (0.014, -0.060), (-0.026, -0.066), (-0.040, 0.000)], 0.0130, "polymer", 0.0040),
        side_plate([(-0.043, 0.026), (-0.010, 0.026), (0.006, -0.040), (-0.024, -0.050)], 0.0136, "olive", 0.0010),
        *[bar(a, b, 0.0035, 0.0050, "polymer") for a, b in zip(guard, guard[1:])],
        # Skeleton stock: hinge, two bars, brace and butt.
        block(0.060, 0.082, 0.052, 0.110, 0.0140, "metal", cut=0.005, taper=0.002),
        bar((0.078, 0.098), (0.232, 0.096), 0.0055, 0.0120, "metal"),
        bar((0.078, 0.062), (0.232, 0.014), 0.0055, 0.0110, "metal"),
        bar((0.158, 0.094), (0.170, 0.036), 0.0045, 0.0080, "metal"),
        block(0.130, 0.205, 0.1010, 0.1070, 0.0100, "olive", cut=0.0025, taper=0.002),                     # cheek rest
        side_plate([(0.226, 0.108), (0.246, 0.110), (0.250, 0.000), (0.232, -0.004)], 0.0130, "polymer", 0.0035),
        side_plate([(0.2450, 0.107), (0.2530, 0.105), (0.2565, 0.003), (0.2490, 0.001)], 0.0120, "black", 0.0020),
        ghost_ring(), front_sight(),
    )


def tube_side(z, y, radius, x0, x1, colour, sides=8):
    """A pin through the side of the gun."""
    a = np.arange(sides) / sides * 2 * np.pi
    return loft([np.c_[np.full(sides, x), y + np.sin(a) * radius, z + np.cos(a) * radius] for x in (x0, x1)], colour)


def trigger():
    return join(side_plate([(-0.0880, 0.050), (-0.0790, 0.050), (-0.0745, 0.034), (-0.0760, 0.020), (-0.0815, 0.020), (-0.0830, 0.034)], 0.0032, "black", 0.0008))


def handle():
    """The charging handle: a stem out of the slot and a knob."""
    return join(block(-0.2095, -0.2005, 0.0905, 0.0975, 0.0050, "steel", x=-0.0205),
                tube_side(-0.2050, 0.0940, 0.0072, -0.0245, -0.0390, "worn"),
                tube_side(-0.2050, 0.0940, 0.0080, -0.0290, -0.0340, "black"))


def magazine():
    # The spine curves forward: (z of the front edge, z of the back edge, y front, y back).
    steps = [(-0.2060, -0.1520, 0.0500, 0.0500), (-0.2110, -0.1560, 0.0080, 0.0120), (-0.2190, -0.1630, -0.0320, -0.0250),
             (-0.2300, -0.1735, -0.0700, -0.0600), (-0.2430, -0.1860, -0.1060, -0.0930)]
    c = 0.0030

    def ring(step, w=0.0112):
        f, b, yf, yb = step
        at = lambda t, x: (x, yf + (yb - yf) * t, f + (b - f) * t)
        k = c / abs(b - f)
        return [at(0, -w + c), at(0, w - c), at(k, w), at(1 - k, w), at(1, w - c), at(1, -w + c), at(1 - k, -w), at(k, -w)]
    ribs = [side_plate([(f + 0.012, yf - 0.004), (f + 0.016, yf - 0.004), (f2 + 0.017, y2 + 0.004), (f2 + 0.013, y2 + 0.004)], 0.0119, "metal", 0.0005)
            for (f, _, yf, _), (f2, _, y2, _) in zip(steps[1:], steps[2:])]
    windows = [side_plate([(-0.1885 - 0.004 * i, -0.012 - 0.030 * i), (-0.1825 - 0.004 * i, -0.0115 - 0.030 * i),
                           (-0.1840 - 0.004 * i, -0.0185 - 0.030 * i), (-0.1900 - 0.004 * i, -0.019 - 0.030 * i)], 0.0117, "brass", 0.0004) for i in range(3)]
    floor = [(-0.2465, -0.1830, -0.1050, -0.0905), (-0.2495, -0.1855, -0.1140, -0.0995)]
    return join(loft([ring(s) for s in steps], "black"), *ribs, *windows, loft([ring(s, 0.0130) for s in floor], "polymer"))


def add_node(path, name, shape):
    glb = Glb(path)
    pos, nor, tex = shape
    prim = {"attributes": {}, "material": 0}
    glb.set_primitive(prim, {"POSITION": pos.reshape(-1, 3), "NORMAL": nor.reshape(-1, 3), "TEXCOORD_0": tex.reshape(-1, 2)}, np.arange(len(pos) * 3))
    glb.doc["meshes"].append({"name": name, "primitives": [prim]})
    glb.doc["nodes"].append({"name": name, "mesh": len(glb.doc["meshes"]) - 1})
    glb.doc["scenes"][0]["nodes"].append(len(glb.doc["nodes"]) - 1)
    glb.save(path)


if __name__ == "__main__":
    png = palette()
    gun = OUT / "wpn_marten.glb"
    write(gun, "wpn_marten", body(), png)
    add_node(gun, "part_trigger", trigger())
    add_node(gun, "part_bolt", handle())
    write(OUT / "wpn_marten_mag.glb", "wpn_marten_mag", magazine(), png)
    print("body", len(body()[0]), "trigger", len(trigger()[0]), "handle", len(handle()[0]), "magazine", len(magazine()[0]), "triangles")
