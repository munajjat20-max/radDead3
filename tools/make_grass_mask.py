#!/usr/bin/env python3
"""Where grass may grow, one bit per 2 m square, for `crates/zs_game/src/grass.rs`: dry, gentle,
grassy ground with no road, wall, floor or solid on it.

    python tools/make_grass_mask.py

Run last, after map_windows.py.
"""
import cv2
import numpy as np

from add_services import road_mask
from fix_buildings import SOLIDS, TERRAIN, read_csv
from grow_island import CELL, GRID, SPAWN, sampler

STEP = 2.0
SIDE = 2500    # squares along a side of the 5 km map


def main():
    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    splat = np.fromfile(TERRAIN / "terrain_splat_rgba.bin", np.uint8).reshape(GRID, GRID, 4)
    x = (np.arange(SIDE) + 0.5) * STEP - SPAWN[0]
    z = (np.arange(SIDE) + 0.5) * STEP - SPAWN[1]
    h = sampler(heights)(*np.meshgrid(x, z))
    slope = np.hypot(*np.gradient(h, STEP))
    soil = cv2.resize(splat[..., :2].astype(np.float32).sum(2) / 255, (SIDE, SIDE))
    ok = (h > 1.2) & (slope < 0.7) & (soil > 0.5)

    # The road raster is a little larger than the map: cut it, since squeezing it moves the roads.
    taken = road_mask()[:2 * SIDE, :2 * SIDE].reshape(SIDE, 2, SIDE, 2).max((1, 3))
    for row in np.array(read_csv(SOLIDS)[1:], float):
        cx, cz, hx, hz, yaw = row[:5]
        c, s = np.cos(yaw), np.sin(yaw)
        quad = [(cx + u * c - v * s + SPAWN[0], cz + u * s + v * c + SPAWN[1]) for u, v in
                ((-hx, -hz), (hx, -hz), (hx, hz), (-hx, hz))]
        cv2.fillConvexPoly(taken, np.round(np.array(quad) / STEP - 0.5).astype(np.int32), 1)
    ok &= cv2.dilate(taken, np.ones((3, 3), np.uint8)) == 0

    np.packbits(ok, bitorder="little").tofile(TERRAIN / "grass_mask.bin")
    share = ok.sum() / (h > 0).sum()
    assert 0.3 < share < 0.95, f"grass on {share:.0%} of the land"
    print(f"grass on {share:.0%} of the land")


if __name__ == "__main__":
    main()
