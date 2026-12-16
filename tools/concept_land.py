#!/usr/bin/env python3
"""Makes the land of the concept map: `tools/map_export/concept_heightfield.bin`.

    gcc -O3 -march=native -ffast-math -o /tmp/erode tools/map_export/erode.c -lm
    python tools/concept_land.py /tmp/erode

The coast and river are the ones of `v2_heightfield.bin`; the relief is new: the ridges of
`concept.py`, cut by stream erosion, with flat ground by the river and at the shore.
"""
import subprocess
import sys

import cv2
import numpy as np

import concept
from grow_island import CELL, GRID, ROOT

EXPORT = ROOT / "tools" / "map_export"
N = GRID


def px(es):
    return (np.asarray(es) / CELL).round().astype(np.int32)


def main():
    rng = np.random.default_rng(11)
    old = np.fromfile(EXPORT / "v2_heightfield.bin", "<f4").reshape(N, N)
    water = old <= 0
    harbour = np.zeros((N, N), np.uint8)
    cv2.fillPoly(harbour, [px(concept.east_south(concept.HARBOUR))], 1)
    water = water | (harbour > 0)
    land = ~water
    d = cv2.distanceTransform(land.astype(np.uint8), cv2.DIST_L2, 5) * CELL

    def noise(s):
        a = rng.standard_normal((int(5000 / s) + 3,) * 2).astype(np.float32)
        return cv2.resize(a, (N, N), interpolation=cv2.INTER_CUBIC)

    # Target height of the ridges and how strongly the ground is lifted there.
    target = np.zeros((N, N), np.float32)
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32) * CELL
    warp_x, warp_y = noise(260) * 45 + noise(110) * 18, noise(260) * 45 + noise(110) * 18
    for pts, width in concept.RIDGES:
        es = concept.east_south(np.array(pts)[:, :2])
        for (a, b), (ha, hb) in zip(zip(es, es[1:]), zip([p[2] for p in pts], [p[2] for p in pts[1:]])):
            ab = b - a
            t = np.clip(((xx + warp_x - a[0]) * ab[0] + (yy + warp_y - a[1]) * ab[1]) / (ab @ ab), 0, 1)
            dist = np.hypot(xx + warp_x - a[0] - t * ab[0], yy + warp_y - a[1] - t * ab[1])
            target = np.maximum(target, (ha + (hb - ha) * t) * np.exp(-(dist / width) ** 2))
    uplift = np.clip((0.08 + target / 80) * (1 + 0.3 * noise(220) + 0.2 * noise(100)), 0.03, None).astype(np.float32)

    base = np.where(water, np.minimum(old, -2.2), 0).astype(np.float32)
    start = (np.clip(d / 400, 0, 1) * 2 + noise(120) * 0.6).astype(np.float32)
    out = subprocess.run(sys.argv[1], input=start.tobytes() + uplift.tobytes() + base.tobytes()
                         + water.astype(np.uint8).tobytes(), capture_output=True, check=True).stdout
    eroded = np.frombuffer(out[: N * N * 4], np.float32).reshape(N, N).copy()
    eroded = cv2.GaussianBlur(eroded, (0, 0), 1.0)
    # Erosion gives the gullies; the traced ridges give how high each place stands.
    rough = eroded / np.maximum(cv2.GaussianBlur(eroded, (0, 0), 14), 1e-3)
    rolling = 5 + 5 * noise(420) + 2.5 * noise(160)
    h = np.maximum(rolling, 2.5) + target * np.clip(0.25 + 0.75 * rough, 0.35, 1.3)

    river = np.zeros((N, N), np.uint8)
    cv2.polylines(river, [px(concept.east_south(concept.RIVER))], False, 1, 9)
    river = (river > 0) & water
    by_river = cv2.distanceTransform((~river).astype(np.uint8), cv2.DIST_L2, 5) * CELL
    h = np.minimum(h, 2.6 + np.maximum(by_river - 40, 0) * 0.12 + np.maximum(by_river - 220, 0) * 0.25)
    h = np.minimum(h, 1.2 + d * 0.09 + np.maximum(d - 130, 0) * 0.35)   # beaches and coastal slopes
    h = np.where(land, np.maximum(h, 0.6), 0).astype(np.float32)
    for _ in range(80):   # slopes steeper than about 40 degrees slide
        low = cv2.erode(h, np.ones((3, 3), np.uint8))
        h = np.where(land & (h - low > 8.2), low + 8.2 + (h - low - 8.2) * 0.5, h).astype(np.float32)
    h[water] = np.minimum(old[water], -2.2)
    h.astype("<f4").tofile(EXPORT / "concept_heightfield.bin")
    dry = h[land]
    print("peak %.0f  median %.1f  p90 %.1f" % (h.max(), np.median(dry), np.percentile(dry, 90)))


if __name__ == "__main__":
    main()
