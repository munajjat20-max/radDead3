#!/usr/bin/env python3
"""Works out where each gun sits when looking down its sights.

The sight points were measured from the baked models in
`crates/zs_game/assets/models` (gun space: origin at the shooting-hand grip,
muzzle toward -z, y up). The rear sight is the top of the rear sight, the
front sight is the top of the front post. The gun is pitched until the line
through them is level, then moved until the rear sight sits straight ahead of
the eye at the eye relief distance (the distance from the eye to the rear sight). The printed numbers go into `hold` in
`crates/zs_core/src/weapon_hold.rs` (`ads` and `ads_pitch`).

Run again whenever a gun model or its grip origin changes.
"""
import math

GUNS = {
    #            rear sight (x, y, z)        front sight (x, y, z)         eye relief  drop
    "M1911":    ((0.0, 0.0718, -0.0040),     (0.0, 0.0703, -0.1680),       0.34,       0.000),
    "Glock19":  ((0.0, 0.0716, 0.0152),      (0.0, 0.0711, -0.1355),       0.34,       0.000),
    # The notch and post `tools/gun_parts.py` adds. The eye is far enough back to be behind the
    # receiver, not inside it.
    "Ak47":     ((0.0, 0.1045, -0.1480),     (0.0, 0.1045, -0.4370),       0.363,      0.000),
    # Through the middle of the ghost ring to the top of the post (`make_marten.py`).
    "Marten":   ((0.0, 0.1460, -0.0070),     (0.0, 0.1460, -0.3380),       0.21,       0.000),
}

# The Aligned Games guns were measured in their own model space; this moves a
# point into gun space (origin at the grip, the same numbers as ALIGNED in
# prepare_weapons.py).
def at_grip(point, grip):
    return tuple(round(p - g, 4) for p, g in zip(point, grip))


ALIGNED = {
    #            grip                    rear sight (model space)   front sight (model space)  eye relief  drop
    "M4":       ((0.0, -0.010, 0.190),  (0.0, 0.1240, 0.100),      (0.0, 0.1220, -0.260),      0.23,       0.000),
    # Only a bead: the eye looks 8 mm over the receiver, so the bead stands clear of it.
    "Shotgun":  ((0.0, 0.060, 0.250),   (0.0, 0.1010, 0.050),      (0.0, 0.0990, -0.490),      0.32,       0.000),
    # The AWM is aimed through its scope: rear is the eyepiece, front the objective.
    # The round lens (SCOPE_LENS_* in weapons.rs) sits at the eyepiece end.
    # The scope's tube axis, measured from the baked model: it sits 3.5 mm left of the
    # gun's centre line, so the gun is moved 3.5 mm right to put the scope in the middle.
    "Awm":      ((0.0, -0.005, 0.330),  (-0.0035, 0.1029, 0.3412), (-0.0035, 0.1029, -0.090),  0.07,       0.000),
    # The UMP9's points are measured from (0, -0.065, 0.065) below its grip.
    "Ump9":     ((0.0, -0.065, 0.065),  (0.0, 0.0880, 0.0356),     (0.0, 0.0956, -0.2862),     0.21,       0.000),
}
for name, (grip, rear, front, relief, drop) in ALIGNED.items():
    GUNS[name] = (at_grip(rear, grip), at_grip(front, grip), relief, drop)

if __name__ == "__main__":
    for name, (rear, front, relief, drop) in GUNS.items():
        pitch = math.atan((front[1] - rear[1]) / (front[2] - rear[2]))
        c, s = math.cos(pitch), math.sin(pitch)
        rear_y = rear[1] * c - rear[2] * s
        rear_z = rear[1] * s + rear[2] * c
        ads = (-rear[0], -rear_y - drop, -relief - rear_z)
        print(f"{name}: ads = Vec3::new({ads[0]:.4f}, {ads[1]:.4f}, {ads[2]:.4f}), ads_pitch = {pitch:.4f}")
