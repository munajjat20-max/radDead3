# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "scipy", "soundfile"]
# ///
"""Makes RadDead's sound effects from nothing but maths and seeded noise.

No recording or other sound file is read, so the results are our own work.
Brick and glass come from `break_sounds.py`; the menu music is Wans's own.

    uv run tools/make_sounds.py [folder]      (default: target/own_audio)
"""
import sys
import zlib
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import butter, fftconvolve, sosfilt

ROOT = Path(__file__).resolve().parents[1]
RATE = 44100
OUT = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "target" / "own_audio"
MADE = {}


# ---- building blocks ----

def seeded(name):
    return np.random.default_rng(zlib.crc32(name.encode()))


def silence(seconds):
    return np.zeros(int(seconds * RATE))


def clock(seconds):
    return np.arange(int(seconds * RATE)) / RATE


@lru_cache(maxsize=None)
def sieve(low, high, order):
    if low and high:
        return butter(order, [low, high], "band", fs=RATE, output="sos")
    return butter(order, low or high, "high" if low else "low", fs=RATE, output="sos")


def band(x, low=None, high=None, order=2):
    """Keeps what lies between `low` and `high` hertz."""
    return sosfilt(sieve(low, high, order), x)


def level(x, rms):
    return x * rms / (np.sqrt(np.mean(x**2)) + 1e-12)


def peak(x, top):
    return x * top / (np.abs(x).max() + 1e-12)


def add(out, x, at, gain=1.0, wrap=False):
    """Mixes `x` into `out` from second `at`; `wrap` carries the end round to the start of a loop."""
    i = int(at * RATE)
    if wrap:
        np.add.at(out, (i + np.arange(x.size)) % out.size, x * gain)
    elif i < out.size:
        x = x[: out.size - i]
        out[i : i + x.size] += x * gain


def burst(rng, seconds, decay, low=None, high=None, attack=0.0005):
    t = clock(seconds)
    x = rng.normal(0, 1, t.size)
    if low or high:
        x = level(band(x, low, high), 1.0)
    return x * np.exp(-t / decay) * np.minimum(t / attack, 1)


def sweep(seconds, start, end, fall, decay):
    """A low thump whose pitch drops from `start` to `end`."""
    t = clock(seconds)
    f = end + (start - end) * np.exp(-t / fall)
    return np.sin(2 * np.pi * np.cumsum(f) / RATE) * np.exp(-t / decay)


def curve(n, points):
    """A line through evenly spread `points`, `n` samples long, with rounded corners."""
    at = np.linspace(0, len(points) - 1, n)
    i = np.minimum(at.astype(int), len(points) - 2)
    f = at - i
    f = f * f * (3 - 2 * f)
    p = np.asarray(points, float)
    return p[i] * (1 - f) + p[i + 1] * f


def wander(rng, n, hertz):
    """Slow random movement of about `hertz`, spread 1."""
    knots = rng.normal(0, 1, max(3, int(n / RATE * hertz) + 2))
    return curve(n, knots)


def echo(rng, x, seconds, high, wet, first=0.004):
    """Adds the reverberation of a place: decaying noise plus a few early reflections."""
    t = clock(seconds)
    tail = band(rng.normal(0, 1, t.size), 120, high) * np.exp(-6.9 * t / seconds)
    tail[: int(first * RATE)] = 0
    for _ in range(7):
        tail[int(rng.uniform(first, first + 0.035) * RATE) % t.size] += rng.choice([-1, 1]) * 2.0
    tail /= np.sqrt(np.sum(tail**2))
    return np.concatenate([x, np.zeros(t.size)]) + wet * np.concatenate([fftconvolve(x, tail), [0.0]])


def room(rng, x):
    return echo(rng, x, 0.7, 4200, 0.55)


def behind_wall(rng, x):
    return echo(rng, band(x, None, 750), 0.5, 900, 0.4)


def modal_ring(rng, base, modes, seconds=0.25):
    """Inharmonic metallic modes: (ratio, amp, decay_s)."""
    t = clock(seconds)
    out = np.zeros_like(t)
    for ratio, amp, decay in modes:
        f = base * ratio * rng.uniform(0.985, 1.015)
        if f >= RATE * 0.45:
            continue
        out += amp * np.sin(2.0 * np.pi * f * t + rng.uniform(0.0, 2.0 * np.pi)) * np.exp(-t / max(decay, 1e-4))
    return out


def modal_click(rng, base=2400.0, weight=0.5, decay=0.016):
    """Crisp metallic click with inharmonic overtones and mechanical thump."""
    modes = [(1.0, 1.0, decay), (1.58, 0.55, decay * 0.65), (2.71, 0.32, decay * 0.45), (4.12, 0.16, decay * 0.3)]
    out = modal_ring(rng, base, modes, max(0.08, decay * 8))
    add(out, burst(rng, out.size / RATE, decay * 0.35, 1400, 9500, 0.0002), 0.0, 0.45)
    add(out, burst(rng, out.size / RATE, decay * 0.9, 120, 900, 0.0004), 0.0, weight)
    return peak(out, 1.0)


def brass_bounces(rng, out, start, bounces=3, pitch=5200.0, gain=0.10):
    """Tiny metallic brass shell casing clinks bouncing on concrete."""
    t = start
    amp = gain
    for _ in range(bounces):
        modes = [
            (1.0, 1.0, rng.uniform(0.014, 0.026)),
            (1.63, 0.65, rng.uniform(0.010, 0.018)),
            (2.41, 0.40, rng.uniform(0.007, 0.013)),
            (3.29, 0.22, rng.uniform(0.004, 0.008)),
        ]
        clink = modal_ring(rng, pitch * rng.uniform(0.95, 1.08), modes, 0.11)
        tick = burst(rng, 0.012, 0.0012, 3000, 13000, 0.0001)
        clink[: tick.size] += 0.35 * tick
        add(out, peak(clink, 1.0), t, amp)
        t += rng.uniform(0.075, 0.16)
        amp *= rng.uniform(0.52, 0.68)


def room_ir(rng, seconds, high=4800.0, decay=0.28, early_end=0.048, early_count=26, stereo=False):
    """Synthetic concrete-room impulse response with dense early reflections."""
    n = int(round(seconds * RATE))
    channels = 2 if stereo else 1
    ir = np.zeros((channels, n), dtype=np.float64)
    t = np.arange(n) / RATE
    for c in range(channels):
        for _ in range(early_count):
            delay = rng.uniform(0.004, early_end)
            idx = int(round(delay * RATE))
            if idx < n:
                sign = 1.0 if rng.random() > 0.45 else -1.0
                ir[c, idx] += sign * rng.uniform(0.18, 0.72) * np.exp(-delay / (decay * 0.65))
        tail = rng.normal(0.0, 1.0, n) * np.exp(-t / decay) * np.minimum(t / 0.012, 1.0)
        tail = band(tail, 120.0, high, order=2)
        ir[c] += tail * 0.22
        ir[c] = peak(ir[c], 1.0)
    return ir if stereo else ir[0]


def convolve_room(rng, x, seconds, high=4800.0, decay=0.28, wet=0.90):
    ir = room_ir(rng, seconds, high=high, decay=decay, stereo=False)
    wet_sig = fftconvolve(x, ir, mode="full")[: x.size + int(round(seconds * RATE))]
    wet_sig = level(wet_sig, np.sqrt(np.mean(x**2)) + 1e-12) * wet
    out = np.zeros_like(wet_sig)
    out[: x.size] += x
    out += wet_sig
    return out


def convolve_stereo_hall(rng, x_stereo, seconds=1.6, decay=0.72, high=3200.0, wet=0.65):
    ir = room_ir(rng, seconds, high=high, decay=decay, early_end=0.075, early_count=32, stereo=True)
    out_len = x_stereo.shape[1] + ir.shape[1] - 1
    out = np.zeros((2, out_len), dtype=np.float64)
    out[:, : x_stereo.shape[1]] += x_stereo
    for c in range(2):
        w = fftconvolve(x_stereo[c], ir[c], mode="full")
        w = level(w, np.sqrt(np.mean(x_stereo[c] ** 2)) + 1e-12) * wet
        out[c] += w
    return out


def ring(rng, base, modes, decay, seconds=0.25):
    """Struck metal: a handful of clashing tones, the high ones dying first."""
    t = clock(seconds)
    out = np.zeros(t.size)
    for k in range(modes):
        f = min(base * (1 + 0.83 * k) * rng.uniform(0.92, 1.08), 15000)
        out += np.sin(2 * np.pi * f * t + rng.uniform(0, 6)) * np.exp(-t * (1 + 0.5 * k) / decay) / (1 + 0.45 * k)
    return out


def click(rng, base=2400, weight=0.5, decay=0.016):
    """A metal part hitting its stop; `weight` is how heavy it is."""
    out = ring(rng, base, 7, decay) * 0.5
    add(out, burst(rng, 0.03, 0.003, 1500, 9000), 0, 0.30)
    add(out, sweep(0.09, 320, 130, 0.01, 0.018), 0, weight)
    return out


def slide(rng, seconds, low=900, high=5500):
    """Metal or plastic dragged along metal."""
    n = int(seconds * RATE)
    grit = 0.5 + 0.5 * np.abs(wander(rng, n, 90))
    return band(rng.normal(0, 1, n), low, high) * grit * np.sin(np.pi * np.linspace(0, 1, n)) ** 0.6


def cloth(rng, seconds):
    n = int(seconds * RATE)
    return slide(rng, seconds, 350, 2600) * np.clip(0.5 + 0.6 * wander(rng, n, 14), 0, None)


def bubble(rng, low=180, high=900):
    """One wet pop: a short tone gliding up."""
    t = clock(rng.uniform(0.015, 0.05))
    f = rng.uniform(low, high) * (1 + rng.uniform(0.3, 1.2) * t / t[-1])
    return np.sin(2 * np.pi * np.cumsum(f) / RATE) * np.sin(np.pi * t / t[-1]) ** 2


def save(name, x, top=0.9, rms=None, fade=0.02):
    """Writes one clip. `x` is mono, or two rows for stereo; `rms` levels a loop and skips the fades."""
    # Vorbis can overshoot a peak by a quarter, so loud clips stay well under 1.
    x = np.atleast_2d(x)
    x = x - x.mean(axis=1, keepdims=True)
    if rms:
        x = level(x, rms)
        x = np.tanh(x / 0.9) * 0.9
    else:
        n = int(fade * RATE)
        x[:, -n:] *= np.linspace(1, 0, n)
        x = peak(x, top)
    assert np.isfinite(x).all() and np.abs(x).max() < 1.0 and np.sqrt(np.mean(x**2)) > 0.004, name
    path = OUT / f"{name}.ogg"
    path.parent.mkdir(parents=True, exist_ok=True)
    with sf.SoundFile(path, "w", RATE, x.shape[0], format="OGG", subtype="VORBIS") as f:
        # shortcut: small blocks, because libsndfile can crash writing a long Vorbis clip in one go
        for i in range(0, x.shape[1], 4096):
            f.write(x[:, i : i + 4096].T)
    MADE[name] = x.shape[1] / RATE


# ---- guns ----

# crack: the sharp front. boom: (start, end hertz, decay) of the thump. body: (low, high hertz, decay)
# of the blast. tail: seconds the open land carries it. drive: how hard it is squashed.
GUNS = {
    "pistol": dict(crack=1.05, boom=(245, 72, 0.052), body=(210, 4400, 0.036), tail=1.1, drive=2.6, action=2550, shell=6000),
    "glock": dict(crack=1.18, boom=(295, 92, 0.042), body=(260, 5600, 0.028), tail=0.95, drive=2.7, action=3450, shell=6100),
    "rifle": dict(crack=1.35, boom=(195, 48, 0.088), body=(135, 4300, 0.062), tail=1.55, drive=3.4, action=1850, shell=5000),
    "m4": dict(crack=1.35, boom=(215, 58, 0.072), body=(180, 4600, 0.048), tail=1.45, drive=3.0, action=2550, shell=5400),
    "shotgun": dict(crack=1.15, boom=(165, 36, 0.145), body=(70, 3200, 0.105), tail=1.65, drive=3.8, action=None, shell=None),
    "sniper": dict(crack=1.75, boom=(175, 32, 0.165), body=(85, 4800, 0.105), tail=2.45, drive=4.0, action=None, shell=4200),
    "smg": dict(crack=1.08, boom=(270, 88, 0.034), body=(300, 5600, 0.026), tail=0.85, drive=2.4, action=3250, shell=6300),
    "ump9": dict(crack=0.95, boom=(225, 68, 0.048), body=(210, 4100, 0.036), tail=0.95, drive=2.6, action=2250, shell=5800),
}


def blast(rng, gun):
    out = silence(0.75)
    f0, f1, decay = gun["boom"]
    low, high, hold = gun["body"]
    # Supersonic whip / muzzle snap (first 8ms)
    add(out, burst(rng, 0.025, 0.0018, 2800, 15200, 0.00008), 0.0, 0.72 * gun["crack"])
    add(out, burst(rng, 0.045, 0.0045, 1100, 6200, 0.00015), 0.0003, 0.55 * gun["crack"])
    # Explosive gas burst (body) + chest punch / sub thump
    add(out, burst(rng, 0.45, hold, low, high, 0.00035), 0.0005, 0.78)
    add(out, sweep(0.42, f0, f1, 0.016, decay), 0.0005, 1.35)
    add(out, burst(rng, 0.38, decay * 1.9, 42, 260, 0.0012), 0.001, 0.62)
    # Bodycam mic capsule saturation / soft limiting + slight transient bite
    drive = gun["drive"]
    compressed = np.tanh(out * drive) / np.tanh(drive * 0.85)
    add(compressed, burst(rng, 0.008, 0.0009, 3200, 12500, 0.00005), 0.0, 0.24 * gun["crack"])
    return compressed


def pump(rng, out, back, forward):
    """The shotgun's pump, stopping at `back` and `forward`."""
    add(out, slide(rng, 0.13, 450, 3800), back - 0.125, 0.16)
    add(out, modal_click(rng, 1080, 0.95, 0.024), back, 0.42)
    add(out, sweep(0.08, 260, 95, 0.012, 0.020), back, 0.25)
    add(out, modal_click(rng, 2150, 0.2, 0.008), back + 0.03, 0.14)
    add(out, slide(rng, 0.13, 550, 4400), forward - 0.12, 0.19)
    add(out, modal_click(rng, 1380, 1.0, 0.022), forward, 0.50)
    add(out, sweep(0.09, 340, 120, 0.010, 0.018), forward, 0.30)


def gun_shots():
    for name, gun in GUNS.items():
        rng = seeded(f"shot {name}")
        shot = blast(rng, gun)
        works = silence(1.5)
        if gun["action"]:
            # The action comes home 0.08 s after the shot (`gun_action::after_shot`).
            add(works, slide(rng, 0.038, 1600, 7400), 0.028, 0.10)
            add(works, modal_click(rng, gun["action"], 0.32, 0.011), 0.038, 0.18)
            add(works, modal_click(rng, gun["action"] * 1.2, 0.42, 0.012), 0.078, 0.22)
            if name in ("m4", "rifle"):
                spring = modal_ring(rng, 1450, [(1.0, 0.6, 0.06), (1.92, 0.25, 0.04)], 0.16)
                add(works, band(spring, 900, 4200), 0.042, 0.045)
        elif name == "shotgun":
            pump(rng, works, 0.42, 0.64)
            for dt, g in [(0.82, 0.11), (0.94, 0.065), (1.03, 0.035)]:
                hull = 0.45 * modal_ring(rng, rng.uniform(2100, 2500), [(1.0, 0.8, 0.014), (1.85, 0.4, 0.009)], 0.06)
                tap = burst(rng, 0.018, 0.0025, 1100, 4200, 0.0002)
                hull[: tap.size] += 0.55 * tap
                add(works, peak(hull, 1.0), dt, g)
        else:
            for at, base in [(0.52, 2300), (0.68, 1500), (0.88, 1700), (1.00, 2100)]:
                add(works, modal_click(rng, base, 0.6, 0.02), at, 0.18)
            add(works, slide(rng, 0.14), 0.54, 0.06)
            add(works, slide(rng, 0.15), 0.73, 0.06)
        # Outdoors: the blast rolls away over the land, with slapback reflections off buildings and trees.
        n = int(gun["tail"] * RATE)
        out = np.zeros(max(n + int(0.75 * RATE), works.size if not gun["action"] else 0))
        add(out, shot, 0)
        roll = burst(rng, gun["tail"], gun["tail"] / 5.0, 65, 850, 0.028)
        add(out, roll, 0.018, 0.12)
        add(out, burst(rng, gun["tail"] * 0.8, gun["tail"] / 8.5, 650, 2900, 0.018), 0.018, 0.042)
        for frac, cutoff, gain in [(0.08, 2100, 0.12), (0.16, 1550, 0.085), (0.28, 1150, 0.065), (0.45, 820, 0.042)]:
            add(out, band(shot, 140, cutoff), frac * gun["tail"], gain)
        add(out, works, 0)
        if gun["shell"]:
            shell_at = 0.46 if gun["action"] else 1.12
            brass_bounces(rng, out, shell_at, bounces=3, pitch=gun["shell"], gain=0.095)
        save(f"guns/{name}_single", out, 0.84, fade=0.12)
        # Indoors: realistic concrete-room early reflections + tail, with echoing shell casing.
        inside = convolve_room(rng, shot, seconds=0.95 + 0.30 * gun["tail"], high=5200, decay=0.28 + 0.03 * gun["tail"], wet=0.92)
        inside = np.tanh(inside * 1.42) / np.tanh(1.42)
        full = np.zeros(max(inside.size, works.size if not gun["action"] else 0))
        add(full, inside, 0)
        add(full, works, 0, 1.15)
        if gun["shell"]:
            shell_dry = silence(max(1.6, full.size / RATE))
            brass_bounces(rng, shell_dry, 0.46 if gun["action"] else 1.12, bounces=3, pitch=gun["shell"], gain=0.12)
            shell_wet = convolve_room(rng, shell_dry, seconds=0.55, high=6500, decay=0.19, wet=0.55)
            add(full, shell_wet, 0, 0.85)
        save(f"guns/{name}_room", full, 0.84, fade=0.14)


def dry_fires():
    bases = dict(pistol=2500, glock=3100, rifle=1900, m4=2600, shotgun=1700, sniper=2200, p90=3300, ump9=2300)
    for name, base in bases.items():
        rng = seeded(f"dry {name}")
        out = silence(0.22)
        add(out, click(rng, base * 1.5, 0.1, 0.006), 0.0, 0.25)
        add(out, click(rng, base, 0.45, 0.012), 0.022, 1.0)
        save(f"guns/{name}_dry_fire", out, 0.5)


def reloads():
    """Magazine out, pouch, magazine in, charge: at the shares of the reload in `zs_core::reload`."""
    # (seconds from `weapon.rs`, tone, the bolt's moments: (share, share of full loudness))
    guns = {
        "pistol": (1.8, 2300, [(0.91, 1.0)]),
        "glock": (1.6, 2900, [(0.91, 0.9)]),
        "rifle": (2.5, 1500, [(0.89, 0.8), (0.93, 1.0)]),
        "m4": (2.3, 2300, [(0.87, 1.0)]),
        "smg": (2.4, 2800, [(0.88, 0.7), (0.92, 0.9)]),
        "ump9": (2.2, 2000, [(0.87, 1.1)]),
        "sniper": (3.4, 1700, [(0.84, 0.5), (0.88, 0.8), (0.92, 0.8), (0.94, 0.6)]),
    }
    for name, (length, tone, bolt) in guns.items():
        rng = seeded(f"reload {name}")
        out = silence(length)
        small = name in ("pistol", "glock")
        off, gone = (0.05, 0.12) if small else (0.10, 0.24)
        add(out, cloth(rng, 0.25), 0.0, 0.13)
        add(out, modal_click(rng, tone * 1.35, 0.25, 0.008), off * length, 0.48)
        add(out, slide(rng, (gone - off) * length, 650, 3900), off * length, 0.26)
        add(out, modal_ring(rng, 520 if not small else 780, [(1.0, 0.7, 0.05), (2.1, 0.3, 0.03)], 0.12), (off + 0.03) * length, 0.10)
        add(out, cloth(rng, 0.18 * length), 0.29 * length, 0.24)
        add(out, burst(rng, 0.08, 0.030, 1800, 6200, 0.012), 0.34 * length, 0.06)
        add(out, modal_click(rng, tone * 0.72, 0.42, 0.010), 0.48 * length, 0.18)
        add(out, slide(rng, 0.12 * length, 750, 4400), 0.64 * length, 0.27)
        # Firm palm slap + solid metallic latch lock
        add(out, sweep(0.08, 220, 75, 0.01, 0.022), 0.768 * length, 0.42)
        add(out, modal_click(rng, tone * 0.85, 0.95, 0.022), 0.772 * length, 0.92)
        add(out, modal_click(rng, tone * 1.45, 0.22, 0.009), 0.772 * length + 0.016, 0.48)
        for share, loud in bolt:
            add(out, slide(rng, 0.055, 1100, 5800), share * length - 0.055, 0.19)
            add(out, modal_click(rng, tone * 1.05, 0.95, 0.022), share * length, 0.95 * loud)
            add(out, modal_click(rng, tone * 1.55, 0.28, 0.011), share * length + 0.004, 0.40 * loud)
        add(out, cloth(rng, 0.16), 0.92 * length, 0.10)
        save(f"reloads/{name}_reload", out, 0.74)
    # The shotgun: four shells and a pump, as `shell_motion` moves the hand.
    rng, length = seeded("reload shotgun"), 3.2
    out = silence(length)
    trip = (0.80 - 0.08) / 4
    for k in range(4):
        start = 0.08 + trip * k
        add(out, cloth(rng, 0.18), (start + 0.25 * trip) * length, 0.14)
        add(out, slide(rng, 0.09, 900, 5000), (start + 0.80 * trip) * length, 0.22)
        add(out, click(rng, rng.uniform(1500, 1750), 0.6, 0.014), (start + 0.95 * trip) * length, 0.55)
    pump(rng, out, 0.925 * length, 0.985 * length - 0.02)
    save("reloads/shotgun_pump", out, 0.6)


# ---- hits ----

def splat(rng, seconds, weight, wet, bone):
    out = silence(seconds)
    add(out, sweep(0.2, 170, 55, 0.02, 0.03 + 0.03 * weight), 0, weight)
    add(out, burst(rng, 0.25, 0.025 + 0.02 * wet, 250, 2400), 0, 0.45)
    for _ in range(int(10 + 45 * wet)):
        add(out, bubble(rng), 0.01 + rng.exponential(0.05), rng.uniform(0.04, 0.22) * wet)
    for _ in range(int(9 * bone)):
        add(out, burst(rng, 0.02, 0.002, 1100, 6500), rng.uniform(0, 0.035), rng.uniform(0.3, 0.8) * bone)
    return np.tanh(out * 1.5)


def impacts():
    for name, weight, wet, bone in [("head", 1.05, 0.85, 1.25), ("torso", 1.2, 0.7, 0.1), ("arm", 0.6, 0.4, 0.5), ("leg", 0.9, 0.5, 0.4)]:
        for n in range(1, 4):
            save(f"impacts/hit_{name}_{n:02}", splat(seeded(f"hit {name} {n}"), 0.52 if name == "head" else 0.45, weight, wet, bone), 0.84 if name == "head" else 0.8, fade=0.08)
    for n in range(1, 8):
        rng = seeded(f"head_explode {n}")
        out = splat(rng, 1.1, 1.4, 1.2, 1.5)
        add(out, burst(rng, 0.5, 0.07, 180, 1800), 0.01, 0.35)
        # Pieces landing.
        for _ in range(16):
            at = rng.uniform(0.15, 0.85)
            add(out, burst(rng, 0.05, 0.008, 300, 2200), at, rng.uniform(0.05, 0.18))
            add(out, bubble(rng), at, rng.uniform(0.05, 0.15))
        save(f"impacts/head_explode_{n:02}", out, 0.9, fade=0.15)
    rng = seeded("concrete")
    out = silence(0.65)
    add(out, burst(rng, 0.045, 0.0045, 1400, 11500, 0.0001), 0.0, 0.95)
    add(out, sweep(0.11, 480, 130, 0.012, 0.022), 0.0, 0.78)
    add(out, burst(rng, 0.18, 0.024, 300, 2600, 0.001), 0.002, 0.42)
    add(out, modal_ring(rng, 3850, [(1.0, 0.8, 0.018), (1.71, 0.5, 0.011)], 0.09), 0.003, 0.22)
    for _ in range(26):
        at = rng.uniform(0.025, 0.48)
        g = rng.uniform(0.04, 0.18) * np.exp(-at * 2.5)
        add(out, burst(rng, 0.028, rng.uniform(0.002, 0.006), 1700, 9600, 0.0003), at, g)
    save("impacts/impact_concrete", out, 0.82, fade=0.08)
    rng = seeded("metal ricochet")
    out = silence(0.88)
    clang_modes = [(1.0, 1.0, 0.11), (1.47, 0.72, 0.085), (2.19, 0.55, 0.065), (3.04, 0.35, 0.042), (4.32, 0.20, 0.028)]
    add(out, modal_ring(rng, 980, clang_modes, 0.55), 0.0, 0.72)
    add(out, burst(rng, 0.03, 0.003, 1800, 12000, 0.0001), 0.0, 0.85)
    add(out, sweep(0.09, 360, 110, 0.01, 0.02), 0.0, 0.45)
    rt = clock(0.68)
    s = rt / rt[-1]
    base_f = 3400.0 * (1.0 - 0.62 * (s**0.72))
    wobble = 1.0 + 0.045 * np.sin(2.0 * np.pi * (48.0 - 24.0 * s) * rt)
    rphase = 2.0 * np.pi * np.cumsum(base_f * wobble) / RATE
    whine = (np.sin(rphase) + 0.30 * np.sin(2.0 * rphase) + 0.10 * np.sin(3.0 * rphase)) * np.minimum(rt / 0.012, 1.0) * np.exp(-rt / 0.22)
    add(out, band(whine, 600, 7500), 0.012, 0.50)
    save("impacts/impact_metal_ricochet", out, 0.82, fade=0.10)
    rng = seeded("dirt")
    out = silence(0.45)
    add(out, sweep(0.2, 150, 60, 0.02, 0.04), 0, 1.0)
    add(out, burst(rng, 0.3, 0.045, 200, 1700), 0, 0.5)
    for _ in range(25):
        add(out, burst(rng, 0.03, 0.004, 700, 4000), rng.uniform(0.03, 0.3), rng.uniform(0.02, 0.08))
    save("impacts/impact_dirt", out, 0.7, fade=0.08)


def footfall(rng, drag):
    out = silence(0.5)
    add(out, sweep(0.12, 130, 58, 0.015, 0.025), 0.12, 0.8)
    add(out, burst(rng, 0.1, 0.016, 250, 2600), 0.12, 0.30)
    add(out, slide(rng, 0.14 + 0.1 * drag, 500, 3800), 0.0, 0.22 * drag)
    return out


def bodies():
    out = silence(2.0)
    rng = seeded("steps")
    # Uneven, one foot dragging.
    for at, drag in [(0.02, 0.3), (0.55, 1.0), (1.02, 0.35), (1.56, 1.0)]:
        add(out, footfall(rng, drag), at, rng.uniform(0.85, 1.0), wrap=True)
    save("zombie_female/zombie_footsteps", out, 0.7, fade=0.001)
    rng = seeded("fall")
    out = silence(1.2)
    for at, loud in [(0.0, 0.5), (0.16, 1.0), (0.27, 0.6), (0.42, 0.3)]:
        add(out, sweep(0.3, 120, 42, 0.03, 0.06), at, loud)
        add(out, burst(rng, 0.2, 0.03, 150, 1400), at, 0.4 * loud)
        add(out, cloth(rng, 0.2), at, 0.25 * loud)
    save("zombie_female/body_fall_ragdoll", out, 0.8, fade=0.1)
    save("zombie_female/body_fall_ragdoll_room", room(rng, out), 0.8, fade=0.1)


# ---- voices ----

# Resonances of a throat (hertz) saying each vowel.
VOWELS = {
    "ah": (730, 1090, 2440, 3400),
    "uh": (520, 1000, 2400, 3300),
    "oh": (450, 800, 2500, 3300),
    "oo": (310, 870, 2250, 3200),
    "eh": (560, 1750, 2500, 3500),
    "er": (480, 1250, 1650, 3200),
}


def throat(rng, seconds, pitch, vowels, loud, size=1.0, rough=0.5, breath=0.3, gurgle=0.0, growl=0.0):
    """A voice: pulses from the vocal cords plus breath, shaped by a throat moving through `vowels`.

    `pitch` (hertz) and `loud` are curves over the clip. `size` over 1 is a longer throat.
    """
    n = int(seconds * RATE)
    f = curve(n, pitch) * (1 + 0.035 * rough * wander(rng, n, 9) + 0.02 * rough * wander(rng, n, 45))
    phase = np.cumsum(f) / RATE
    cycle, part = phase.astype(int), phase % 1.0
    # Damaged cords: every pulse differs, and every second one is weaker (heard an octave down).
    each = 1 + rough * 0.25 * rng.normal(0, 1, cycle[-1] + 1)
    each[1::2] *= 1 - 0.6 * rough
    open_ = np.clip(part / 0.62, 0, 1)
    flow = np.where(part < 0.62, np.sin(np.pi * open_**1.6) ** 2, 0.0) * each[cycle]
    cords = level(np.diff(flow, prepend=0.0), 1.0)
    air = level(band(rng.normal(0, 1, n), 400, 7000), 1.0) * (0.35 + flow)
    source = cords + 0.4 * breath * air
    if growl:
        source = source * (1 + growl * np.sin(2 * np.pi * np.cumsum(27 + 5 * wander(rng, n, 5)) / RATE)) + growl * 0.15 * air
    out = np.zeros(n)
    at = np.linspace(0, len(vowels) - 1, n)
    for i, vowel in enumerate(vowels):
        said = np.zeros(n)
        for k, centre in enumerate(VOWELS[vowel]):
            centre = centre / size * rng.uniform(0.95, 1.05)
            width = 70 + 0.09 * centre
            said += level(band(source, centre - width, centre + width, 1), 1.0) * (1.0, 0.55, 0.16, 0.06)[k]
        out += said * np.clip(1 - np.abs(at - i), 0, 1)
    out += 0.25 * level(band(source, None, 300), 1.0)
    if gurgle:
        wet = np.zeros(n)
        for _ in range(int(seconds * 38)):
            add(wet, bubble(rng, 140, 650), rng.uniform(0, seconds), rng.uniform(0.3, 1.0))
        out = out * (1 - 0.45 * gurgle * np.clip(wander(rng, n, 22), 0, 1.5)) + gurgle * 1.1 * wet
    edge = np.minimum(1, np.minimum(np.arange(n), np.arange(n)[::-1]) / (0.025 * RATE))
    return np.tanh(out * (1.0 + rough)) * curve(n, loud) * edge


# cue: (seconds, pitch curve as shares of the voice's own, vowels, loudness curve, how it sounds, peak)
CUES = {
    "alert": ((0.8, 1.2), (0.9, 1.5, 1.7, 1.2), "uh ah eh", (0.3, 1, 0.9, 0), dict(rough=0.8, breath=0.45, growl=0.35), 0.85),
    "attack": ((0.6, 0.9), (1.3, 2.0, 1.8, 1.1), "er ah ah", (0.7, 1, 0.8, 0), dict(rough=1.0, breath=0.6, growl=0.55), 0.9),
    "attack_lunge": ((0.9, 1.3), (1.0, 1.6, 2.2, 1.5, 1.0), "uh eh ah uh", (0.3, 0.7, 1, 0.8, 0), dict(rough=1.0, breath=0.6, growl=0.6), 0.85),
    "death": ((1.6, 2.4), (1.5, 1.3, 0.9, 0.7, 0.55), "ah uh oh oo", (1, 0.8, 0.5, 0.3, 0), dict(rough=0.7, breath=0.6, gurgle=0.7), 0.85),
    "groan": ((1.6, 2.6), (0.85, 1.05, 0.95, 0.75), "oo uh oh uh", (0.1, 1, 0.8, 0), dict(rough=0.55, breath=0.35, gurgle=0.2), 0.7),
    "groan_low": ((1.8, 2.8), (0.65, 0.75, 0.68, 0.55), "oo oh uh", (0.1, 1, 0.8, 0), dict(rough=0.8, breath=0.4, gurgle=0.3), 0.7),
    "hit": ((0.28, 0.45), (1.6, 1.3, 0.9), "ah uh", (1, 0.7, 0), dict(rough=0.8, breath=0.6), 0.85),
    "idle": ((1.2, 2.2), (0.7, 0.8, 0.72, 0.8, 0.65), "er uh er oo", (0.1, 0.8, 0.3, 0.9, 0), dict(rough=0.9, breath=0.8, gurgle=0.7), 0.6),
    "run": ((0.8, 1.3), (0.9, 1.2, 1.1, 0.9), "er uh ah er", (0.4, 1, 0.9, 0), dict(rough=0.9, breath=0.6, growl=0.7), 0.8),
    "walk": ((0.9, 1.6), (0.75, 0.9, 0.75), "uh er uh", (0.1, 1, 0), dict(rough=0.6, breath=0.8, gurgle=0.3), 0.6),
}
FEMALE_FOUR = ("attack_lunge", "groan_low", "run", "walk")


def male_voices():
    voices("male", "m", 92, 1.12)


def female_voices():
    voices("female", "f", 172, 0.95)


def voices(folder, letter, own, size):
    for cue, (span, pitch, vowels, loud, how, top) in CUES.items():
        if folder == "male" and cue in ("attack_lunge", "groan_low"):
            continue
        count = 4 if folder == "male" or cue in FEMALE_FOUR else 5
        for n in range(1, count + 1):
            name = f"zombie_{folder}/zombie_{letter}_{cue}_{n:02}"
            rng = seeded(name)
            # Each number is its own corpse: another pitch, throat and pace.
            base = own * rng.uniform(0.82, 1.2)
            hertz = [base * p * rng.uniform(0.92, 1.08) for p in pitch]
            x = throat(rng, rng.uniform(*span), hertz, vowels.split(), loud, size * rng.uniform(0.93, 1.1), **how)
            save(name, echo(rng, x, 0.25, 3000, 0.10), top)
            save(f"{name}_room", room(rng, x), top)


# ---- the place ----

def looped(make, seconds, fade=2.0):
    """`make(n)` as a loop without a seam: the end fades into the start."""
    n, f = int(seconds * RATE), int(fade * RATE)
    x = make(n + f)
    k = np.linspace(0, np.pi / 2, f)
    x[:f] = x[:f] * np.sin(k) + x[n:] * np.cos(k)
    return x[:n]


def wind(rng, low, high, gusts):
    def make(n):
        x = np.zeros(n)
        for k in range(5):
            f = low * (high / low) ** (k / 4)
            puff = np.clip(0.55 + gusts * 0.4 * wander(rng, n, 0.35), 0.05, None) ** 1.5
            x += level(band(rng.normal(0, 1, n), f * 0.75, f * 1.3), 1.0) * puff / (1 + k)
        return x
    return make


def rain(rng, low, high, drops, tone):
    def make(n):
        x = level(band(rng.normal(0, 1, n), low, high), 1.0) * (1 + 0.12 * wander(rng, n, 0.6))
        for _ in range(int(n / RATE * drops)):
            add(x, burst(rng, 0.02, rng.uniform(0.001, 0.005), *tone), rng.uniform(0, n / RATE), rng.uniform(0.3, 2.2))
        return x
    return make


def sea(rng):
    def make(n):
        x = 0.25 * level(band(rng.normal(0, 1, n), 60, 500), 1.0)
        at = -2.0
        while at < n / RATE:
            # Swell, break, then the foam drawing back.
            t = clock(8.0)
            rise = np.exp(-(((t - 2.6) / 1.0) ** 2))
            foam = np.where(t > 2.6, np.exp(-(t - 2.6) / 1.8), 0) * np.minimum(1, np.maximum(t - 2.4, 0) / 0.4)
            wave = level(band(rng.normal(0, 1, t.size), 80, 900), 1.0) * rise + 0.55 * level(band(rng.normal(0, 1, t.size), 900, 7000), 1.0) * foam
            skip = max(0.0, -at)
            add(x, wave[int(skip * RATE) :], max(at, 0.0), rng.uniform(0.7, 1.1))
            at += rng.uniform(4.0, 6.0)
        return x
    return make


def chirp(rng, hertz):
    """One short bird note, gliding."""
    t = clock(rng.uniform(0.04, 0.14))
    s = t / t[-1]
    f = hertz * (1 + rng.uniform(-0.25, 0.25) * s + rng.uniform(0, 0.08) * np.sin(2 * np.pi * rng.uniform(15, 45) * t))
    p = 2 * np.pi * np.cumsum(f) / RATE
    return (np.sin(p) + 0.12 * np.sin(2 * p)) * np.sin(np.pi * s) ** 1.5


def birds(rng, seconds):
    out = silence(seconds)
    for _ in range(11):
        # One bird calls its own phrase a few times.
        own, notes, far = rng.uniform(2200, 5200), rng.integers(2, 7), rng.uniform(0.15, 1.0)
        phrase = [(k * rng.uniform(0.09, 0.2), own * rng.uniform(0.8, 1.25)) for k in range(notes)]
        start = rng.uniform(0, seconds)
        for repeat in range(rng.integers(1, 4)):
            for at, hertz in phrase:
                add(out, chirp(rng, hertz), (start + repeat * rng.uniform(1.4, 2.2) + at) % seconds, far, wrap=True)
    return out


def crickets(rng, seconds):
    out = silence(seconds)
    for _ in range(9):
        hertz, far = rng.uniform(3900, 5100), rng.uniform(0.1, 0.8)
        # A whole number of calls to the loop, so it closes on itself.
        calls = rng.integers(int(seconds * 1.4), int(seconds * 2.4))
        first = rng.uniform(0, seconds)
        t = clock(0.13)
        call = np.sin(2 * np.pi * hertz * t) * np.clip(np.sin(2 * np.pi * 23 * t), 0, 1) ** 1.5
        for k in range(calls):
            if rng.random() < 0.9:
                add(out, call, (first + k * seconds / calls) % seconds, far * rng.uniform(0.8, 1.0), wrap=True)
    return out


def ambience():
    length = 24.0

    def loop(name, make, rms, indoor=None, indoor_rms=None):
        """Two different renders, left and right; `indoor` also writes the version heard through walls."""
        two = np.stack([make(seeded(f"{name} {ear}")) for ear in "LR"])
        # A little of each ear in the other, so headphones do not feel split.
        two = two + 0.35 * two[::-1]
        save(f"ambience/{name}", two, rms=rms)
        if indoor:
            # Filtered over two rounds of the loop, so the filter's start is not at the seam.
            muffled = np.stack([band(np.tile(x, 2), None, 600)[x.size :] for x in two])
            save(f"ambience/{indoor}", muffled, rms=indoor_rms)

    loop("wind", lambda r: looped(wind(r, 90, 900, 1.0), length), 0.12, "wind_indoor", 0.09)
    loop("night_wind", lambda r: looped(wind(r, 70, 520, 1.5), length), 0.12, "night_wind_indoor", 0.09)
    loop("ocean_waves", lambda r: looped(sea(r), length), 0.12, "ocean_waves_indoor", 0.09)
    loop("rain", lambda r: looped(rain(r, 500, 9000, 260, (1800, 9000)), length), 0.11, "rain_indoor", 0.09)
    loop("rain_on_roof", lambda r: looped(rain(r, 180, 2200, 420, (350, 2600)), length), 0.11)
    loop("birds", lambda r: birds(r, length) + 0.004 * r.normal(0, 1, int(length * RATE)), 0.07, "birds_indoor", 0.04)
    loop("crickets_night", lambda r: crickets(r, length), 0.07, "crickets_night_indoor", 0.04)

    def hum(r):
        t = clock(length)
        # Whole hertz, so the tones meet themselves at the seam.
        tones = sum(np.sin(2 * np.pi * f * t + r.uniform(0, 6)) / (k + 1) for k, f in enumerate((50, 100, 150)))
        air = looped(lambda n: level(band(r.normal(0, 1, n), 45, 290), 1.0), length)
        vent = looped(lambda n: level(band(r.normal(0, 1, n), 240, 820), 1.0), length)
        return 0.12 * tones + 0.65 * air + 0.18 * vent

    indoor_two = np.stack([hum(seeded(f"indoor_room {ear}")) for ear in "LR"])
    indoor_two = indoor_two + 0.42 * indoor_two[::-1]
    rng_fx = seeded("indoor_room_fx")
    # Subtle panned distant water drips and structural creaks wrapped seamlessly into the loop.
    for at, pan, pitch in [(3.2, 0.25, 1180), (9.8, 0.78, 1340), (17.6, 0.35, 1060)]:
        dt = clock(0.075)
        f = pitch * (1.0 + 0.65 * (dt / dt[-1]) ** 0.7)
        drip = np.sin(2.0 * np.pi * np.cumsum(f) / RATE) * np.exp(-dt / 0.018)
        add(indoor_two[0], drip * (1.0 - pan), at, 0.45, wrap=True)
        add(indoor_two[1], drip * pan, at, 0.45, wrap=True)
        add(indoor_two[0], drip * (1.0 - pan), at + 0.21, 0.14, wrap=True)
        add(indoor_two[1], drip * pan, at + 0.21, 0.14, wrap=True)
    for at, pan, f0 in [(6.4, 0.72, 195.0), (14.8, 0.22, 152.0)]:
        dur = 0.85
        ct = clock(dur)
        phase = np.cumsum(18.0 + 16.0 * np.sin(np.pi * ct / dur)) / RATE
        pulses = np.where((phase % 1.0) < 0.08, 1.0, 0.0) * rng_fx.uniform(0.5, 1.0, ct.size)
        creak = band(pulses, f0 * 0.8, f0 * 4.5) + 0.35 * band(rng_fx.normal(0, 1, ct.size), f0 * 1.4, f0 * 3.2) * (np.sin(np.pi * ct / dur) ** 1.5)
        creak = peak(creak * np.sin(np.pi * ct / dur) ** 1.2, 1.0)
        add(indoor_two[0], creak * (1.0 - pan), at, 0.38, wrap=True)
        add(indoor_two[1], creak * pan, at, 0.38, wrap=True)
    save("ambience/indoor_room", indoor_two, rms=0.07)

    # Dark horror tension drone (16s seamless stereo loop).
    drone_len = 16.0
    def make_drone(r, side):
        def inner(n):
            t = np.arange(n) / RATE
            det = -0.35 if side == 0 else 0.35
            d1, a1 = 36.71, 55.0
            sub = (
                0.55 * np.sin(2 * np.pi * d1 * t + r.uniform(0, 6))
                + 0.30 * np.sin(2 * np.pi * (d1 * 2 + det * 0.25) * t + r.uniform(0, 6))
                + 0.28 * np.sin(2 * np.pi * (a1 + det * 0.18) * t + r.uniform(0, 6))
                + 0.12 * np.sin(2 * np.pi * (d1 * 3 + det * 0.5) * t + r.uniform(0, 6))
            )
            swell = 0.5 + 0.5 * np.sin(2 * np.pi * (t / drone_len) + side * 1.1)
            bow = level(band(r.normal(0, 1, n), 195, 420, 3), 1.0)
            bow_hi = level(band(r.normal(0, 1, n), 580, 960, 3), 1.0)
            wind_hiss = level(band(r.normal(0, 1, n), 85, 520), 1.0) * 0.18
            return 0.72 * sub + 0.28 * bow * (0.35 + 0.65 * swell) + 0.10 * bow_hi * (swell**2) + wind_hiss
        return looped(inner, drone_len)
    drone_two = np.stack([make_drone(seeded(f"horror_drone {ear}"), c) for c, ear in enumerate("LR")])
    drone_two = drone_two + 0.30 * drone_two[::-1]
    drone_two = np.stack([band(np.tile(ch, 2), None, 2200)[ch.size :] for ch in drone_two])
    save("ambience/horror_tension_drone", drone_two, rms=0.14)

    # Night dread reveal sting (4.5s stereo one-shot).
    rng = seeded("night dread sting")
    dur = 3.2
    t = clock(dur)
    dry = np.zeros((2, t.size))
    sub = sweep(dur, 118, 28, 0.22, 1.15)
    slam = burst(rng, 0.45, 0.09, 60, 1400, 0.002)
    add(dry[0], sub, 0, 0.95)
    add(dry[1], sub, 0, 0.95)
    add(dry[0], slam, 0, 0.55)
    add(dry[1], slam, 0, 0.55)
    for c in range(2):
        r = seeded(f"sting ch {c}")
        screech = np.zeros_like(t)
        for f in (311.1, 329.6, 466.2, 659.3, 932.3):
            ff = f * r.uniform(0.996, 1.004)
            vibr = 1.0 + 0.008 * np.sin(2 * np.pi * r.uniform(3.2, 5.4) * t)
            ph = 2 * np.pi * np.cumsum(ff * vibr) / RATE
            screech += np.sin(ph) + 0.45 * np.sin(2 * ph) + 0.2 * np.sin(3 * ph)
        env = np.minimum(t / 0.14, 1.0) * np.exp(-np.maximum(t - 0.14, 0.0) / 1.15)
        dry[c] += peak(band(screech * env, 220, 4200), 0.65)
    dry = np.tanh(dry * 1.4) / np.tanh(1.4)
    wet = convolve_stereo_hall(rng, dry, seconds=1.6, decay=0.72, high=3200, wet=0.65)[:, : int(4.5 * RATE)]
    save("ambience/night_dread_sting", wet, 0.86, fade=0.7)

    rng = seeded("crow")
    out = silence(2.6)
    for k in range(3):
        caw = throat(rng, rng.uniform(0.32, 0.42), (430, 560, 520, 400), ["ah", "eh", "ah"], (0.5, 1, 0.8, 0), 0.55, 1.0, 0.7, growl=0.5)
        add(out, band(caw, 700, 6000), 0.05 + 0.62 * k, rng.uniform(0.8, 1.0))
    save("ambience/crow_night", echo(rng, out, 1.2, 2600, 0.30, 0.03), 0.7)
    save("ambience/crow_night_indoor", behind_wall(rng, out), 0.45)

    rng = seeded("wolf")
    out = silence(6.5)
    for at, seconds, base, loud in [(0.0, 4.2, 330, 1.0), (1.7, 3.8, 415, 0.55)]:
        n = int(seconds * RATE)
        f = base * curve(n, (0.72, 1.25, 1.5, 1.48, 1.35, 0.85)) * (1 + 0.008 * np.sin(2 * np.pi * 5.2 * clock(seconds)[:n]) + 0.006 * wander(rng, n, 7))
        p = 2 * np.pi * np.cumsum(f) / RATE
        tone = np.sin(p) + 0.38 * np.sin(2 * p) + 0.14 * np.sin(3 * p) + 0.05 * np.sin(4 * p)
        tone += 0.05 * level(band(rng.normal(0, 1, n), 400, 2500), 1.0)
        add(out, tone * curve(n, (0, 0.7, 1, 0.95, 0.7, 0)), at, loud)
    save("ambience/wolf_howl", echo(rng, out, 2.6, 1800, 0.9, 0.05), 0.7, fade=0.3)
    save("ambience/wolf_howl_indoor", behind_wall(rng, out), 0.45, fade=0.3)

    rng = seeded("thunder")
    out = silence(8.0)
    add(out, burst(rng, 1.5, 0.12, 200, 3500, 0.01), 0.1, 0.35)
    for _ in range(14):
        at = rng.exponential(1.5)
        add(out, burst(rng, 4.0, rng.uniform(0.3, 1.1), 28, rng.uniform(90, 420), rng.uniform(0.03, 0.25)), at, np.exp(-at / 2.2) * rng.uniform(0.4, 1.0))
    out = np.tanh(out * 0.6) * np.minimum(1, (8.0 - clock(8.0)) / 3.0)
    save("ambience/thunder", out, 0.95, fade=0.5)
    save("ambience/thunder_indoor", behind_wall(rng, out), 0.7, fade=0.5)


def small_ones():
    rng = seeded("ui click")
    out = silence(0.22)
    add(out, modal_click(rng, 1650, 0.38, 0.007), 0.01, 0.85)
    add(out, sweep(0.04, 620, 290, 0.008, 0.010), 0.01, 0.25)
    save("ui/ui_menu_click", out, 0.42)
    rng = seeded("ui confirm")
    out = silence(0.32)
    add(out, modal_click(rng, 1320, 0.35, 0.008), 0.01, 0.72)
    add(out, modal_ring(rng, 880, [(1.0, 0.6, 0.06), (1.5, 0.3, 0.04)], 0.16), 0.015, 0.26)
    add(out, modal_click(rng, 1980, 0.25, 0.010), 0.082, 0.68)
    add(out, modal_ring(rng, 1320, [(1.0, 0.65, 0.08), (1.5, 0.25, 0.05)], 0.20), 0.085, 0.30)
    save("ui/ui_menu_confirm", out, 0.48)
    rng = seeded("ui back")
    out = silence(0.26)
    add(out, modal_click(rng, 980, 0.45, 0.009), 0.01, 0.78)
    add(out, sweep(0.09, 440, 190, 0.02, 0.028), 0.012, 0.35)
    save("ui/ui_menu_back", out, 0.42)
    rng = seeded("flashlight")
    out = silence(0.16)
    add(out, click(rng, 2700, 0.25, 0.005), 0, 0.5)
    add(out, click(rng, 1900, 0.4, 0.008), 0.035, 1.0)
    save("player/flashlight_click", out, 0.4)


def player_sounds():
    # Dry concrete boot footsteps (two seeded variations)
    for n in (1, 2):
        rng = seeded(f"player step concrete {n}")
        out = silence(0.42)
        add(out, sweep(0.11, rng.uniform(145, 168), 52, 0.014, 0.022), 0.01, 0.85)
        add(out, burst(rng, 0.09, 0.015, 220, 2600, 0.001), 0.01, 0.45)
        add(out, burst(rng, 0.06, 0.011, 900, 5200, 0.002), 0.012, 0.20)
        toe_at = rng.uniform(0.072, 0.088)
        add(out, sweep(0.08, rng.uniform(170, 200), 68, 0.010, 0.016), toe_at, 0.42)
        add(out, burst(rng, 0.07, 0.012, 320, 3400, 0.001), toe_at, 0.28)
        for _ in range(8):
            add(out, burst(rng, 0.018, 0.0025, 1800, 8200, 0.0005), rng.uniform(0.02, 0.16), rng.uniform(0.03, 0.09))
        save(f"player/player_step_concrete_{n:02}", out, 0.72, fade=0.05)

    # Dirt / gravel boot footsteps (two seeded variations)
    for n in (1, 2):
        rng = seeded(f"player step dirt {n}")
        out = silence(0.48)
        add(out, sweep(0.14, rng.uniform(124, 140), 48, 0.018, 0.030), 0.012, 0.85)
        add(out, burst(rng, 0.14, 0.032, 160, 1700, 0.003), 0.012, 0.50)
        add(out, sweep(0.10, rng.uniform(148, 166), 62, 0.012, 0.022), rng.uniform(0.088, 0.102), 0.45)
        add(out, burst(rng, 0.16, 0.036, 550, 4200, 0.005), 0.075, 0.36)
        for _ in range(34):
            add(out, burst(rng, 0.022, rng.uniform(0.002, 0.006), rng.uniform(800, 2200), rng.uniform(3500, 8200), 0.0004), rng.uniform(0.01, 0.26), rng.uniform(0.06, 0.22))
        save(f"player/player_step_dirt_{n:02}", out, 0.74, fade=0.06)

    # Heavy exhausted breathing (4.0s seamless mono loop)
    rng = seeded("player breath heavy")
    out = silence(4.0)
    for cycle in range(2):
        base_t = cycle * 2.0
        in_len = 0.72
        ti = clock(in_len)
        ni = rng.normal(0, 1, ti.size)
        inhale = (
            0.60 * level(band(ni, 480, 1450), 1.0)
            + 0.45 * level(band(ni, 1650, 3200), 1.0)
            + 0.18 * level(band(ni, 3400, 5600), 1.0)
        )
        in_env = (np.sin(np.pi * (ti / in_len)) ** 1.3) * (0.75 + 0.25 * (ti / in_len))
        add(out, inhale * in_env * (1.0 + 0.10 * wander(rng, ti.size, 9.0)), base_t + 0.08, 0.72, wrap=True)
        ex_len = 0.92
        te = clock(ex_len)
        ne = rng.normal(0, 1, te.size)
        exhale = (
            0.70 * level(band(ne, 290, 920), 1.0)
            + 0.48 * level(band(ne, 1050, 2100), 1.0)
            + 0.16 * level(band(ne, 2300, 4200), 1.0)
        )
        ex_env = np.minimum(te / 0.10, 1.0) * np.exp(-np.maximum(te - 0.10, 0.0) / 0.34) * np.minimum((ex_len - te) / 0.12, 1.0)
        add(out, exhale * ex_env, base_t + 0.90, 0.88, wrap=True)
    save("player/player_breath_heavy", out, rms=0.16)

    # Low-HP heartbeat (2.8s seamless mono loop, 4 beats ~86 BPM)
    rng = seeded("player heartbeat low hp")
    out = silence(2.8)
    for k in range(4):
        at = k * 0.70 + 0.06
        lub = sweep(0.18, 86, 36, 0.032, 0.055) + 0.25 * burst(rng, 0.18, 0.035, 35, 130, 0.006)
        add(out, band(lub, 28, 175), at, 1.0, wrap=True)
        dub = sweep(0.14, 104, 42, 0.026, 0.042) + 0.20 * burst(rng, 0.14, 0.028, 42, 155, 0.005)
        add(out, band(dub, 30, 195), at + 0.19, 0.66, wrap=True)
    save("player/player_heartbeat_low_hp", out, rms=0.22)

    # Bodycam double-chirp beep
    rng = seeded("bodycam beep record")
    out = silence(0.36)
    for at, freq, dur, gain in [(0.02, 2350.0, 0.068, 0.85), (0.125, 2960.0, 0.088, 0.95)]:
        t = clock(dur)
        env = np.minimum(t / 0.003, 1.0) * np.minimum((dur - t) / 0.008, 1.0)
        add(out, (np.sin(2 * np.pi * freq * t) + 0.12 * np.sin(4 * np.pi * freq * t)) * env, at, gain)
    add(out, modal_click(rng, 3200, 0.15, 0.005), 0.015, 0.15)
    save("player/bodycam_beep_record", out, 0.58, fade=0.03)

    # Tactical radio squelch & static
    rng = seeded("radio squelch static")
    out = silence(1.25)
    add(out, modal_click(rng, 1850, 0.55, 0.008), 0.01, 0.72)
    add(out, burst(rng, 0.09, 0.028, 420, 3800, 0.002), 0.04, 0.75)
    st_len = 0.86
    st_n = int(st_len * RATE)
    t_st = clock(st_len)
    static = level(band(rng.normal(0, 1, st_n), 380, 3150, 3), 0.24)
    crackle = band(np.where(rng.random(st_n) > 0.9985, rng.uniform(-1, 1, st_n), 0.0), 500, 3400) * 1.4
    carrier = 0.018 * np.sin(2 * np.pi * 1020.0 * t_st)
    add(out, (static + crackle + carrier) * np.minimum(t_st / 0.02, 1.0) * np.minimum((st_len - t_st) / 0.02, 1.0), 0.09, 0.85)
    t_rb = clock(0.055)
    add(out, np.sin(2 * np.pi * 1480.0 * t_rb) * np.minimum(t_rb / 0.003, 1.0) * np.minimum((0.055 - t_rb) / 0.006, 1.0), 0.95, 0.34)
    add(out, burst(rng, 0.14, 0.032, 650, 4200, 0.002), 1.005, 0.82)
    add(out, modal_click(rng, 1420, 0.48, 0.009), 1.08, 0.55)
    save("player/radio_squelch_static", out, 0.74, fade=0.04)


def splashes():
    """A foot, a bullet and a body going into water: a slap, spray falling back, bubbles."""
    for name, seconds, slap, low, high, spray, bubbles, top in [
        ("step", 0.6, 0.035, 250, 2600, 0.12, 5, 0.45),
        ("shot", 0.7, 0.012, 700, 7000, 0.10, 6, 0.6),
        ("splash", 1.6, 0.09, 110, 2200, 0.34, 26, 0.75),
    ]:
        for number in range(1, 4):
            rng = seeded(f"water {name} {number}")
            out = silence(seconds)
            add(out, burst(rng, 0.4, slap * rng.uniform(0.8, 1.2), low, high, 0.002), 0)
            add(out, burst(rng, seconds * 0.8, spray, 900, 7500, spray * 0.4), slap, 0.4)
            for _ in range(bubbles):
                add(out, bubble(rng), slap + rng.exponential(spray), rng.uniform(0.15, 0.5))
            save(f"water/water_{name}_{number:02}", out, top, fade=0.1)

# ---- the crawler, screamer, bloater and riot zombie ----

def special_zombies():
    for n in (1, 2):
        # As long as `SCREAM_SECONDS` in `zs_core::special`: a torn throat, two voices a beat apart.
        rng = seeded(f"scream {n}")
        base = 430 + 60 * n
        rise = (0.7, 1.5, 1.9, 1.75, 1.95, 1.6, 0.9)
        loud = (0.5, 1, 1, 0.95, 1, 0.8, 0)
        x = throat(rng, 1.78, [base * r for r in rise], ["eh", "ah", "eh", "ah"], loud, 0.88, rough=1.0, breath=0.9, growl=0.6)
        x += 0.6 * throat(rng, 1.78, [base * 1.07 * r for r in rise], ["ah", "eh", "ah", "eh"], loud, 0.92, rough=1.0, breath=0.5, growl=0.8)
        x += 0.10 * level(band(rng.normal(0, 1, x.size), 2500, 9000), 1.0) * curve(x.size, loud)
        save(f"zombie_special/scream_{n:02}", x, 0.95, fade=0.05)

        rng = seeded(f"bloater burst {n}")
        out = silence(1.6)
        add(out, sweep(0.7, 150, 34, 0.03, 0.14), 0, 1.6)
        add(out, burst(rng, 0.8, 0.09, 90, 1500), 0, 1.0)
        add(out, splat(rng, 1.0, 1.5, 1.4, 0.4), 0.01, 0.9)
        for _ in range(40):  # what comes down again
            at = 0.2 + rng.exponential(0.32)
            if at < 1.45:
                add(out, burst(rng, 0.06, 0.010, 200, 1900), at, rng.uniform(0.05, 0.22))
                add(out, bubble(rng, 120, 600), at, rng.uniform(0.08, 0.25))
        save(f"zombie_special/bloater_burst_{n:02}", np.tanh(out * 1.3), 0.95, fade=0.2)

    for n in (1, 2, 3):
        rng = seeded(f"armour clank {n}")
        out = silence(0.55)
        add(out, burst(rng, 0.04, 0.003, 2500, 13000, 0.0001), 0, 0.9)
        add(out, ring(rng, rng.uniform(820, 1150), 9, 0.10, 0.5), 0, 0.55)
        add(out, sweep(0.12, 380, 120, 0.012, 0.03), 0, 0.9)
        # The slug whines off.
        t = clock(0.3)
        add(out, np.sin(2 * np.pi * np.cumsum(3600 - 5200 * t) / RATE) * np.exp(-t / 0.07), 0.01, 0.12)
        save(f"zombie_special/armour_clank_{n:02}", out, 0.85, fade=0.1)

    rng = seeded("armour fall")
    out = silence(1.1)
    for at, loud in [(0.0, 1.0), (0.11, 0.6), (0.21, 0.35), (0.38, 0.18)]:
        add(out, sweep(0.3, 110, 40, 0.03, 0.07), at, loud)
        add(out, ring(rng, rng.uniform(420, 700), 8, 0.07, 0.35), at, 0.35 * loud)
        add(out, burst(rng, 0.15, 0.02, 400, 5000), at, 0.4 * loud)
    save("zombie_special/armour_fall", out, 0.85, fade=0.1)

    # Two hauls of the arms to the loop: cloth and wet flesh over grit, a slap as each hand lands.
    rng = seeded("crawl drag")
    out = silence(1.7)
    for at in (0.05, 0.9):
        add(out, burst(rng, 0.12, 0.014, 200, 2200), at, 0.55, wrap=True)
        add(out, slide(rng, 0.62, 250, 2400), at + 0.06, 0.55, wrap=True)
        add(out, cloth(rng, 0.55), at + 0.10, 0.35, wrap=True)
        for _ in range(9):
            add(out, bubble(rng, 120, 520), at + rng.uniform(0.08, 0.7), rng.uniform(0.04, 0.14), wrap=True)
    save("zombie_special/crawl_drag", out, 0.7, fade=0.001)


def run(part):
    globals()[part]()
    return len(MADE)


def main():
    parts = ["ambience", "female_voices", "male_voices", "gun_shots", "dry_fires", "reloads", "impacts", "bodies", "small_ones", "player_sounds", "splashes", "special_zombies"]
    # One clip per name and one seed per name, so the order the parts run in changes nothing.
    with ProcessPoolExecutor(4, max_tasks_per_child=1) as pool:
        made = sum(pool.map(run, parts))
    # Every sound the game asks for; brick, glass and music are made elsewhere.
    assert made == 265, made
    print(f"{made} clips in {OUT}")


if __name__ == "__main__":
    main()
