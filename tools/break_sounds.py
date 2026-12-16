"""Makes the brick and glass breaking sounds (our own, synthesised: nothing to credit).

Writes `assets/audio/impacts/{brick_break,glass_break}_0{1..3}.ogg` with ffmpeg.
"""
import subprocess
from pathlib import Path

import numpy as np

OUT = Path(__file__).resolve().parents[1] / "crates" / "zs_game" / "assets" / "audio" / "impacts"
RATE = 44100


def tail(rng, seconds, start, decay, smooth):
    """A burst of noise from `start`, dying away over `decay`; `smooth` takes the hiss off."""
    n = int(seconds * RATE)
    t = np.arange(n) / RATE - start
    noise = np.convolve(rng.uniform(-1, 1, n), np.ones(smooth) / smooth, "same")
    return noise * np.where(t >= 0, np.exp(-np.maximum(t, 0) / decay), 0.0)


def glass(rng):
    seconds = 0.9
    t = np.arange(int(seconds * RATE)) / RATE
    bright = rng.uniform(-1, 1, t.size)
    out = np.diff(bright, prepend=0.0) * np.exp(-t / 0.05) * 0.5
    # Shards ringing as they land, one after another.
    for _ in range(45):
        start = rng.uniform(0, 0.5) ** 1.7
        since = np.maximum(t - start, 0)
        ring = np.sin(2 * np.pi * rng.uniform(2200, 9000) * since) * np.exp(-since / rng.uniform(0.01, 0.08))
        out += np.where(t >= start, ring, 0.0) * rng.uniform(0.05, 0.25) * np.exp(-start * 3)
    return out


def brick(rng):
    seconds = 0.6
    t = np.arange(int(seconds * RATE)) / RATE
    out = tail(rng, seconds, 0.0, 0.035, 12) * 3.0 + np.sin(2 * np.pi * rng.uniform(90, 140) * t) * np.exp(-t / 0.05)
    # Crumbs falling after the knock.
    for _ in range(14):
        out += tail(rng, seconds, rng.uniform(0.04, 0.35), 0.008, 4) * rng.uniform(0.15, 0.5)
    return out


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, make in [("glass_break", glass), ("brick_break", brick)]:
        for n in range(1, 4):
            rng = np.random.default_rng(n * 101 + len(name))
            wave = make(rng)
            wave = (wave / np.abs(wave).max() * 0.85 * 32767).astype("<i2")
            assert wave.size and np.abs(wave).max() > 10000, "silent"
            path = OUT / f"{name}_{n:02}.ogg"
            subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "s16le", "-ar", str(RATE), "-ac", "1",
                            "-i", "-", "-c:a", "libvorbis", "-q:a", "4", str(path)], input=wave.tobytes(), check=True)
            print(path.name, path.stat().st_size)


if __name__ == "__main__":
    main()
