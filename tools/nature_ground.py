#!/usr/bin/env python3
"""Textures for the ground and water shaders (`terrain.wgsl`, `water.wgsl`), all made here:

- `ground_layers.bin`: five tiling 256 px layers with their mipmaps (grass, forest litter, dirt,
  rock, sand). RG = normal, B = height, A = accent (straw, dry leaves, pebbles, lichen, shells).
  The colours are in the shader, so one read gives a layer's colour, bumps and blend height.
- `ground_noise.png`: tiling soft noise, four kinds, for patches and for the waves on the water.
- `land_cover.png`: the island at 1024 px. R = tree cover, G = road verge, B = burnt woods,
  A = water depth (255 = 4 m or more).
- `far_trees.bin`: every tree worth seeing from afar, 8 bytes each (`src/grass/far_trees.rs`).

    python tools/nature_ground.py

Run after make_grass_mask.py (it reads the finished trees and roads).
"""
import cv2
import numpy as np

from add_services import road_mask
from fix_buildings import INSTANCES, TERRAIN, read_csv
from grow_island import GRID, SPAWN
from make_trees import BURNS, FAR

SIZE = 256
COVER = 1024
SIDE = 5000.0


def soft(rng, size, waves, falloff=1.0):
    """Tiling noise in 0..1 with up to `waves` waves along a side."""
    f = np.fft.fftfreq(size) * size
    r = np.hypot(*np.meshgrid(f, f))
    band = np.where((r > 0) & (r <= waves), 1 / np.maximum(r, 1) ** falloff, 0)
    n = np.fft.ifft2(np.fft.fft2(rng.standard_normal((size, size))) * band).real
    lo, hi = np.percentile(n, (1, 99))
    return np.clip((n - lo) / (hi - lo), 0, 1)


def stamp(canvas, draw):
    """Calls `draw(canvas, dx, dy)` at every offset that wraps a shape round the tile's edges."""
    for dx in (-SIZE, 0, SIZE):
        for dy in (-SIZE, 0, SIZE):
            draw(canvas, dx, dy)


def strokes(height, accent, rng, count, length, width, share, level):
    """Blades, twigs or needles laid at random, later ones on top."""
    for _ in range(count):
        x, y, a = rng.uniform(0, SIZE), rng.uniform(0, SIZE), rng.uniform(0, 2 * np.pi)
        n = rng.uniform(*length)
        tip = (x + np.cos(a) * n, y + np.sin(a) * n)
        up, dry = float(rng.uniform(*level)), float(rng.random() < share)
        line = lambda c, dx, dy, v: cv2.line(c, (int(x + dx), int(y + dy)), (int(tip[0] + dx), int(tip[1] + dy)), v, width)
        stamp(height, lambda c, dx, dy: line(c, dx, dy, up))
        stamp(accent, lambda c, dx, dy: line(c, dx, dy, dry))


def spots(height, accent, rng, count, radius, share, level, squash=(0.45, 1.0)):
    """Leaves, pebbles or lumps laid at random, later ones on top."""
    for _ in range(count):
        x, y, a = rng.uniform(0, SIZE), rng.uniform(0, SIZE), rng.uniform(0, 180)
        r = rng.uniform(*radius)
        axes = (max(int(r), 1), max(int(r * rng.uniform(*squash)), 1))
        up, dry = float(rng.uniform(*level)), float(rng.random() < share)
        blob = lambda c, dx, dy, v: cv2.ellipse(c, (int(x + dx), int(y + dy)), axes, a, 0, 360, v, -1)
        stamp(height, lambda c, dx, dy: blob(c, dx, dy, up))
        stamp(accent, lambda c, dx, dy: blob(c, dx, dy, dry))


def layers():
    rng = np.random.default_rng(7)
    out = []
    blank = lambda: np.zeros((SIZE, SIZE), np.float32)

    h, a = soft(rng, SIZE, 24).astype(np.float32) * 0.35, blank()    # grass: short blades over soil
    strokes(h, a, rng, 5200, (3, 9), 1, 0.22, (0.35, 1.0))
    out.append((h, a, 1.6))

    h, a = soft(rng, SIZE, 20).astype(np.float32) * 0.3, blank()    # forest litter: leaves and twigs
    spots(h, a, rng, 1500, (2, 5), 0.5, (0.3, 0.8))
    strokes(h, a, rng, 130, (10, 34), 1, 0.0, (0.8, 1.0))
    out.append((h, a, 1.8))

    h, a = (0.6 * soft(rng, SIZE, 14) + 0.25 * soft(rng, SIZE, 90, 0.3)).astype(np.float32), blank()    # dirt
    spots(h, a, rng, 260, (1, 4), 1.0, (0.7, 1.0), (0.6, 1.0))
    out.append((h, a, 2.2))

    # rock: ledges broken by cracks
    base = soft(rng, SIZE, 10, 1.4)
    ledge = np.floor(base * 7) / 7 * 0.7 + 0.3 * soft(rng, SIZE, 60, 0.6)
    crack = np.abs(soft(rng, SIZE, 16, 1.0) - 0.5) < 0.012
    h = np.where(crack, 0.05, ledge).astype(np.float32)
    out.append((h, (soft(rng, SIZE, 30, 0.8) > 0.72).astype(np.float32), 3.0))

    y, x = np.mgrid[0:SIZE, 0:SIZE]    # sand: wind ripples, a few shells
    wave = np.sin((y + 14 * soft(rng, SIZE, 5)) * 2 * np.pi / SIZE * 14)
    h, a = (0.45 + 0.18 * wave + 0.25 * soft(rng, SIZE, 100, 0.2)).astype(np.float32), blank()
    spots(h, a, rng, 60, (1, 2), 1.0, (0.8, 1.0))
    out.append((h, a, 1.2))
    return out


def pack(height, accent, bump):
    """One layer with its mipmaps, as RGBA8."""
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * bump
    dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * bump
    n = np.stack([-dx, -dy, np.ones_like(dx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    texel = np.dstack([n[..., 0] * 0.5 + 0.5, n[..., 1] * 0.5 + 0.5, height, accent])
    levels = []
    while True:
        levels.append(np.round(np.clip(texel, 0, 1) * 255).astype(np.uint8).tobytes())
        if len(texel) == 1:
            return b"".join(levels)
        texel = (texel[0::2, 0::2] + texel[1::2, 0::2] + texel[0::2, 1::2] + texel[1::2, 1::2]) / 4


def land_cover():
    rows = [r for r in read_csv(INSTANCES)[1:] if r[0] == "T" and r[1] != "tree_palm"]
    at = (np.array([(float(r[2]), float(r[4])) for r in rows]) + SPAWN) / SIDE * COVER
    trees = np.zeros((COVER, COVER), np.float32)
    np.add.at(trees, tuple(np.clip(at[:, ::-1].astype(int), 0, COVER - 1).T), 1)
    # 1 where the trees stand about as thick as in the planted forests (one per 50 m2)
    trees = np.clip(cv2.GaussianBlur(trees, (0, 0), 1.8) * 50 / (SIDE / COVER) ** 2, 0, 1)

    roads = cv2.dilate((road_mask()[:int(SIDE), :int(SIDE)] > 0).astype(np.uint8), np.ones((5, 5), np.uint8)).astype(np.float32)
    roads = cv2.resize(cv2.GaussianBlur(roads, (0, 0), 2.5), (COVER, COVER), interpolation=cv2.INTER_AREA)

    east, south = np.meshgrid(*[(np.arange(COVER) + 0.5) * SIDE / COVER - s for s in SPAWN])
    ragged = cv2.resize(soft(np.random.default_rng(3), 256, 40).astype(np.float32), (COVER, COVER))
    burnt = np.zeros((COVER, COVER))
    for x, z, radius in BURNS:
        burnt = np.maximum(burnt, np.clip((radius * (0.75 + 0.5 * ragged) - np.hypot(east - x, south - z)) / 25, 0, 1))

    heights = np.fromfile(TERRAIN / "terrain_heightfield.bin", "<f4").reshape(GRID, GRID)
    # texel centres of the picture on the heightfield's corner-to-corner grid
    k = ((np.arange(COVER) + 0.5) / COVER * (GRID - 1)).astype(np.float32)
    depth = np.clip(-cv2.remap(heights, *np.meshgrid(k, k), cv2.INTER_LINEAR) / 4, 0, 1)
    return np.dstack([trees, np.clip(roads, 0, 1), burnt, depth])


def far_trees():
    """x, z (decimetres from the map's north-west corner), height of the ground (decimetres over
    -20 m), then a byte each for the kind and the size (50 = 1.0). """
    rows = [r for r in read_csv(INSTANCES)[1:] if r[0] == "T" and r[1] in FAR]
    x, z, y, tall = (np.array([float(r[k]) for r in rows]) for k in (2, 4, 3, 7))
    kind = np.array([FAR[r[1]] for r in rows])
    out = np.zeros(len(rows), "<u2,<u2,<u2,u1,u1")
    out["f0"], out["f1"] = np.round((x + SPAWN[0]) * 10), np.round((z + SPAWN[1]) * 10)
    out["f2"], out["f3"], out["f4"] = np.round((y + 20) * 10), kind, np.clip(np.round(tall * 50), 0, 255)
    (TERRAIN / "far_trees.bin").write_bytes(out.tobytes())
    return len(rows)


def save(name, rgba):
    cv2.imwrite(str(TERRAIN / name), cv2.cvtColor(np.round(rgba * 255).astype(np.uint8), cv2.COLOR_RGBA2BGRA))


def main():
    packed = b"".join(pack(*layer) for layer in layers())
    assert len(packed) == 5 * 4 * (4 * SIZE * SIZE - 1) // 3
    (TERRAIN / "ground_layers.bin").write_bytes(packed)
    rng = np.random.default_rng(11)
    save("ground_noise.png", np.dstack([soft(rng, SIZE, 6), soft(rng, SIZE, 24), soft(rng, SIZE, 12), soft(rng, SIZE, 60, 0.7)]))
    cover = land_cover()
    save("land_cover.png", cover)
    land = cover[..., 3] == 0
    share = (cover[..., 0][land] > 0.5).mean()
    assert 0.03 < share < 0.6, f"woods on {share:.0%} of the land"
    print(f"{far_trees()} far trees, woods on {share:.0%} of the land, burnt {(cover[..., 2][land] > 0.5).mean():.1%}")


if __name__ == "__main__":
    main()
